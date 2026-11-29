//! Minimal wgpu -> WebXR presentation probe (T2).
//!
//! This crate uses **unmodified wgpu 30.0.1**. The pinned version already has
//! two of the three primitives from wgpu PR #9350:
//!
//! * `Device::as_webgpu()` -> the raw JS `GPUDevice` for `new XRGPUBinding(session, device)`.
//! * `Device::create_texture_from_webgpu_handle()` -> wrap an XR sub-image
//!   `GPUTexture` as a wgpu render target with no copy.
//!
//! The only missing primitive is `RequestAdapterOptions::xr_compatible`. The JS
//! glue supplies it with a narrow `GPU.prototype.requestAdapter` shim while the
//! XR device is requested. See `docs/spikes/vr-wgpu-probe.md`.
//!
//! No production scene or sim-render code is imported.

use std::cell::RefCell;

use bytemuck::{Pod, Zeroable};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wgpu::util::DeviceExt;

const MAX_VIEWS: usize = 2;
/// 256-byte stride so each per-view uniform binding is aligned.
const VIEW_STRIDE_FLOATS: usize = 64;
const VIEW_UNIFORM_BYTES: u64 = (VIEW_STRIDE_FLOATS * 4) as u64;

const SHADER: &str = r#"
struct Camera {
    proj: mat4x4<f32>,
    view_mat: mat4x4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) color: vec3<f32>,
};
struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec3<f32>,
};

@vertex
fn vs_main(in: VIn) -> VOut {
    var out: VOut;
    out.pos = camera.proj * camera.view_mat * vec4<f32>(in.pos, 1.0);
    out.color = in.color;
    return out;
}

@fragment
fn fs_main(in: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color, 1.0);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Camera {
    proj: [[f32; 4]; 4],
    view_mat: [[f32; 4]; 4],
    _pad: [f32; 32],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 3],
    color: [f32; 3],
}

impl Vertex {
    const ATTRIBS: [wgpu::VertexAttribute; 2] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];

    fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBS,
        }
    }
}

struct Scene {
    pipeline: wgpu::RenderPipeline,
    grid_pipeline: wgpu::RenderPipeline,
    bind_groups: Vec<wgpu::BindGroup>,
    uniform_buffer: wgpu::Buffer,
    cube_buffer: wgpu::Buffer,
    cube_count: u32,
    grid_buffer: wgpu::Buffer,
    grid_count: u32,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
}

struct State {
    device: wgpu::Device,
    queue: wgpu::Queue,
    scene: Option<Scene>,
    encoder: Option<wgpu::CommandEncoder>,
    adapter_info: String,
}

thread_local! {
    static STATE: RefCell<Option<State>> = RefCell::new(None);
}

fn js_err(message: impl Into<String>) -> JsValue {
    JsValue::from_str(&message.into())
}

fn map_format(name: &str) -> Result<wgpu::TextureFormat, JsValue> {
    Ok(match name {
        "rgba8unorm" => wgpu::TextureFormat::Rgba8Unorm,
        "rgba8unorm-srgb" => wgpu::TextureFormat::Rgba8UnormSrgb,
        "bgra8unorm" => wgpu::TextureFormat::Bgra8Unorm,
        "bgra8unorm-srgb" => wgpu::TextureFormat::Bgra8UnormSrgb,
        "rgba16float" => wgpu::TextureFormat::Rgba16Float,
        "depth24plus" => wgpu::TextureFormat::Depth24Plus,
        "depth24plus-stencil8" => wgpu::TextureFormat::Depth24PlusStencil8,
        "depth32float" => wgpu::TextureFormat::Depth32Float,
        other => {
            return Err(js_err(format!(
                "unsupported XR texture format from runtime: {other}"
            )))
        }
    })
}

fn texture_desc(
    label: &'static str,
    width: u32,
    height: u32,
    layers: u32,
    format: wgpu::TextureFormat,
) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: layers.max(1),
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    }
}

fn view_desc(
    format: wgpu::TextureFormat,
    base_array_layer: u32,
    array_layer_count: u32,
    aspect: wgpu::TextureAspect,
) -> wgpu::TextureViewDescriptor<'static> {
    wgpu::TextureViewDescriptor {
        label: Some("xr-subimage-view"),
        format: Some(format),
        dimension: Some(wgpu::TextureViewDimension::D2),
        usage: Some(wgpu::TextureUsages::RENDER_ATTACHMENT),
        aspect,
        base_mip_level: 0,
        mip_level_count: Some(1),
        base_array_layer,
        array_layer_count: Some(array_layer_count.max(1)),
    }
}

fn cube_vertices() -> Vec<Vertex> {
    let center = [0.0f32, 1.35, -2.0];
    let s = 0.22f32;
    let p = |x: f32, y: f32, z: f32| {
        [
            center[0] + x * s,
            center[1] + y * s,
            center[2] + z * s,
        ]
    };
    let faces: [([ [f32; 3]; 4 ], [f32; 3]); 6] = [
        ([p(-1.0, -1.0, 1.0), p(1.0, -1.0, 1.0), p(1.0, 1.0, 1.0), p(-1.0, 1.0, 1.0)], [0.90, 0.25, 0.20]),
        ([p(1.0, -1.0, -1.0), p(-1.0, -1.0, -1.0), p(-1.0, 1.0, -1.0), p(1.0, 1.0, -1.0)], [0.20, 0.85, 0.30]),
        ([p(1.0, -1.0, 1.0), p(1.0, -1.0, -1.0), p(1.0, 1.0, -1.0), p(1.0, 1.0, 1.0)], [0.20, 0.35, 0.90]),
        ([p(-1.0, -1.0, -1.0), p(-1.0, -1.0, 1.0), p(-1.0, 1.0, 1.0), p(-1.0, 1.0, -1.0)], [0.90, 0.85, 0.20]),
        ([p(-1.0, 1.0, 1.0), p(1.0, 1.0, 1.0), p(1.0, 1.0, -1.0), p(-1.0, 1.0, -1.0)], [0.85, 0.20, 0.80]),
        ([p(-1.0, -1.0, -1.0), p(1.0, -1.0, -1.0), p(1.0, -1.0, 1.0), p(-1.0, -1.0, 1.0)], [0.20, 0.80, 0.85]),
    ];
    let mut out = Vec::with_capacity(36);
    for (quad, color) in faces {
        for index in [0usize, 1, 2, 0, 2, 3] {
            out.push(Vertex {
                position: quad[index],
                color,
            });
        }
    }
    out
}

fn grid_vertices() -> Vec<Vertex> {
    let color = [0.22, 0.28, 0.36];
    let half = 6.0f32;
    let step = 0.5f32;
    let y = 0.0f32;
    let mut out = Vec::new();
    let mut x = -half;
    while x <= half + 0.001 {
        out.push(Vertex { position: [x, y, -half], color });
        out.push(Vertex { position: [x, y, half], color });
        x += step;
    }
    let mut z = -half;
    while z <= half + 0.001 {
        out.push(Vertex { position: [-half, y, z], color });
        out.push(Vertex { position: [half, y, z], color });
        z += step;
    }
    out
}

fn build_scene(
    device: &wgpu::Device,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
) -> Scene {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("wgpu-xr-probe shader"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });

    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("camera bgl"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("camera pipeline layout"),
        bind_group_layouts: &[Some(&bind_group_layout)],
        immediate_size: 0,
    });

    let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("camera uniforms"),
        size: VIEW_UNIFORM_BYTES * MAX_VIEWS as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let mut bind_groups = Vec::with_capacity(MAX_VIEWS);
    for view in 0..MAX_VIEWS {
        bind_groups.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera bg"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &uniform_buffer,
                    offset: view as u64 * VIEW_UNIFORM_BYTES,
                    size: wgpu::BufferSize::new(VIEW_UNIFORM_BYTES),
                }),
            }],
        }));
    }

    let vertex_buffers = [Some(Vertex::layout())];
    let color_target = [Some(wgpu::ColorTargetState {
        format: color_format,
        blend: None,
        write_mask: wgpu::ColorWrites::ALL,
    })];

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("cube pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &vertex_buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &color_target,
        }),
        multiview_mask: None,
        cache: None,
    });

    let grid_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("grid pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &vertex_buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::LineList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &color_target,
        }),
        multiview_mask: None,
        cache: None,
    });

    let cube = cube_vertices();
    let cube_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("cube vertices"),
        contents: bytemuck::cast_slice(&cube),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let grid = grid_vertices();
    let grid_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("grid vertices"),
        contents: bytemuck::cast_slice(&grid),
        usage: wgpu::BufferUsages::VERTEX,
    });

    Scene {
        pipeline,
        grid_pipeline,
        bind_groups,
        uniform_buffer,
        cube_buffer,
        cube_count: cube.len() as u32,
        grid_buffer,
        grid_count: grid.len() as u32,
        color_format,
        depth_format,
    }
}

/// Create an XR-compatible wgpu device. The JS glue forces
/// `requestAdapter({ xrCompatible: true })` while this call is in flight.
/// Returns the raw JS `GPUDevice` for `new XRGPUBinding(session, device)`.
#[wasm_bindgen]
pub async fn probe_init_xr() -> Result<JsValue, JsValue> {
    let instance = wgpu::util::new_instance_with_webgpu_detection(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::BROWSER_WEBGPU,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
    .await;

    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        })
        .await
        .map_err(|error| {
            js_err(format!(
                "request_adapter failed (is requestAdapter({{xrCompatible:true}}) returning null?): {error:?}"
            ))
        })?;

    let info = adapter.get_info();
    let adapter_info = format!("{:?} · {}", info.backend, info.name);

    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("wgpu-xr-probe device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            ..Default::default()
        })
        .await
        .map_err(|error| js_err(format!("request_device failed: {error:?}")))?;

    let device_handle = device
        .as_webgpu()
        .ok_or_else(|| {
            js_err(
                "Device::as_webgpu() returned None: wgpu selected a non-BrowserWebGPU backend",
            )
        })?
        .clone();

    STATE.with(|cell| {
        *cell.borrow_mut() = Some(State {
            device,
            queue,
            scene: None,
            encoder: None,
            adapter_info,
        });
    });

    Ok(device_handle.unchecked_into())
}

/// Build the pipelines for the XR layer's preferred formats. Call once after
/// `XRGPUBinding.getPreferredColorFormat()`.
#[wasm_bindgen]
pub fn probe_configure(color_format: &str, depth_format: &str) -> Result<String, JsValue> {
    let color = map_format(color_format)?;
    let depth = map_format(depth_format)?;
    STATE.with(|cell| {
        let mut cell = cell.borrow_mut();
        let state = cell
            .as_mut()
            .ok_or_else(|| js_err("probe_init_xr() has not run"))?;
        if state.scene.is_some() {
            return Ok("already configured".to_string());
        }
        state.scene = Some(build_scene(&state.device, color, depth));
        Ok(format!("color={color:?} depth={depth:?}"))
    })
}

#[wasm_bindgen]
pub fn probe_adapter_info() -> String {
    STATE.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|state| state.adapter_info.clone())
            .unwrap_or_else(|| "not initialised".to_string())
    })
}

#[wasm_bindgen]
pub fn begin_frame() -> Result<(), JsValue> {
    STATE.with(|cell| {
        let mut cell = cell.borrow_mut();
        let state = cell
            .as_mut()
            .ok_or_else(|| js_err("probe_init_xr() has not run"))?;
        state.encoder = Some(
            state
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("xr-frame"),
                }),
        );
        Ok(())
    })
}

/// Render one XR view. `color_texture` / `depth_texture` are the JS `GPUTexture`s
/// from `XRWebGPUSubImage`; `base_array_layer` / `array_layer_count` come from
/// `subImage.getViewDescriptor()`. No copy: wgpu wraps the runtime-owned
/// textures via `create_texture_from_webgpu_handle`.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn render_view(
    color_texture: JsValue,
    depth_texture: JsValue,
    color_width: u32,
    color_height: u32,
    color_layers: u32,
    depth_width: u32,
    depth_height: u32,
    depth_layers: u32,
    base_array_layer: u32,
    array_layer_count: u32,
    viewport_x: f32,
    viewport_y: f32,
    viewport_width: f32,
    viewport_height: f32,
    projection: &[f32],
    view_matrix: &[f32],
    view_index: u32,
) -> Result<(), JsValue> {
    STATE.with(|cell| {
        let mut cell = cell.borrow_mut();

        // Copy the JS handles out before borrowing the rest of the state.
        let color_handle: wgpu::webgpu::GpuTexture = color_texture.unchecked_into();
        let depth_handle: wgpu::webgpu::GpuTexture = depth_texture.unchecked_into();

        let state = cell
            .as_mut()
            .ok_or_else(|| js_err("probe_init_xr() has not run"))?;
        let scene = state
            .scene
            .as_ref()
            .ok_or_else(|| js_err("probe_configure() has not run"))?;

        let color_desc = texture_desc(
            "xr-color-external",
            color_width,
            color_height,
            color_layers,
            scene.color_format,
        );
        let depth_desc = texture_desc(
            "xr-depth-external",
            depth_width,
            depth_height,
            depth_layers,
            scene.depth_format,
        );
        let color_texture =
            state
                .device
                .create_texture_from_webgpu_handle(color_handle, &color_desc, None);
        let depth_texture =
            state
                .device
                .create_texture_from_webgpu_handle(depth_handle, &depth_desc, None);

        let color_view = color_texture.create_view(&view_desc(
            scene.color_format,
            base_array_layer,
            array_layer_count,
            wgpu::TextureAspect::All,
        ));
        let depth_view = depth_texture.create_view(&view_desc(
            scene.depth_format,
            base_array_layer,
            array_layer_count,
            wgpu::TextureAspect::DepthOnly,
        ));

        let mut camera = Camera::zeroed();
        for index in 0..16 {
            camera.proj[index / 4][index % 4] = projection.get(index).copied().unwrap_or(0.0);
            camera.view_mat[index / 4][index % 4] = view_matrix.get(index).copied().unwrap_or(0.0);
        }
        let slot = (view_index as usize) % MAX_VIEWS;
        state.queue.write_buffer(
            &scene.uniform_buffer,
            slot as u64 * VIEW_UNIFORM_BYTES,
            bytemuck::bytes_of(&camera),
        );

        if state.encoder.is_none() {
            state.encoder = Some(
                state
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("xr-frame"),
                    }),
            );
        }
        let encoder = state.encoder.as_mut().unwrap();

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("xr-view"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.02,
                        g: 0.02,
                        b: 0.05,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        pass.set_viewport(
            viewport_x,
            viewport_y,
            viewport_width,
            viewport_height,
            0.0,
            1.0,
        );
        pass.set_pipeline(&scene.pipeline);
        pass.set_bind_group(0, &scene.bind_groups[slot], &[]);
        pass.set_vertex_buffer(0, scene.cube_buffer.slice(..));
        pass.draw(0..scene.cube_count, 0..1);

        pass.set_pipeline(&scene.grid_pipeline);
        pass.set_vertex_buffer(0, scene.grid_buffer.slice(..));
        pass.draw(0..scene.grid_count, 0..1);

        drop(pass);
        Ok(())
    })
}

#[wasm_bindgen]
pub fn end_frame() -> Result<(), JsValue> {
    STATE.with(|cell| {
        let mut cell = cell.borrow_mut();
        let state = cell
            .as_mut()
            .ok_or_else(|| js_err("probe_init_xr() has not run"))?;
        if let Some(encoder) = state.encoder.take() {
            state.queue.submit(Some(encoder.finish()));
        }
        Ok(())
    })
}

/// Non-XR round-trip test for the interop primitives. Creates a texture with
/// wgpu, reads its raw JS handle via `Texture::as_webgpu()`, re-wraps it with
/// `Device::create_texture_from_webgpu_handle()`, renders to it, and reports
/// whether validation accepted the operation. This is the same mechanism the
/// XR path uses for runtime-owned sub-image textures.
#[wasm_bindgen]
pub async fn probe_selftest() -> Result<JsValue, JsValue> {
    let instance = wgpu::util::new_instance_with_webgpu_detection(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::BROWSER_WEBGPU,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
    .await;

    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        })
        .await
        .map_err(|error| js_err(format!("selftest request_adapter failed: {error:?}")))?;
    let info = adapter.get_info();

    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("wgpu-xr-probe selftest"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            ..Default::default()
        })
        .await
        .map_err(|error| js_err(format!("selftest request_device failed: {error:?}")))?;

    let device_as_webgpu = device.as_webgpu().is_some();

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let desc = texture_desc("selftest-source", 64, 64, 1, format);
    let original = device.create_texture(&desc);
    let handle = original
        .as_webgpu()
        .ok_or_else(|| js_err("Texture::as_webgpu() returned None"))?
        .clone();
    let texture_as_webgpu = true;

    let wrapped = device.create_texture_from_webgpu_handle(handle, &desc, None);
    let view = wrapped.create_view(&wgpu::TextureViewDescriptor::default());

    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("selftest encoder"),
    });
    {
        let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("selftest clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.25,
                        g: 0.5,
                        b: 0.75,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    }
    queue.submit(Some(encoder.finish()));

    let validation_error = error_scope.pop().await;
    let wrapped_texture = validation_error.is_none();

    // Keep the original alive until after submit/validation.
    drop(wrapped);
    drop(original);

    let error_text = validation_error
        .map(|error| format!("{error}"))
        .unwrap_or_default();
    let json = format!(
        "{{\"backend\":\"{:?}\",\"adapter\":{},\"device_as_webgpu\":{},\"texture_as_webgpu\":{},\"wrapped_texture\":{},\"validation_error\":{}}}",
        info.backend,
        serde_escape(&info.name),
        device_as_webgpu,
        texture_as_webgpu,
        wrapped_texture,
        serde_escape(&error_text),
    );
    Ok(JsValue::from_str(&json))
}

/// Test A diagnostic: create a wgpu WebGL2 (GL backend) surface on a canvas and
/// report the adapter. Used to show that wgpu owns the canvas context but does
/// not expose a seam for `XRWebGLLayer.framebuffer`.
#[wasm_bindgen]
pub async fn probe_webgl2_surface(canvas: JsValue) -> Result<String, JsValue> {
    let canvas: wgpu::web_sys::HtmlCanvasElement = canvas.unchecked_into();
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::GL,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
        .map_err(|error| js_err(format!("wgpu GL create_surface failed: {error:?}")))?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            ..Default::default()
        })
        .await
        .map_err(|error| js_err(format!("wgpu GL request_adapter failed: {error:?}")))?;
    let info = adapter.get_info();
    Ok(format!("wgpu GL surface adapter: {:?} · {}", info.backend, info.name))
}

fn serde_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}
