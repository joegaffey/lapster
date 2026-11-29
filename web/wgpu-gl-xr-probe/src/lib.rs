//! T3a spike: render a minimal wgpu/WebGL2 scene directly into an
//! externally-owned `WebGLFramebuffer`, including `XRWebGLLayer.framebuffer`.
//!
//! wgpu-hal 30.0.1 already contains `TextureInner::ExternalFramebuffer` and the
//! GLES render pass binds it directly (no blit). The only missing piece was a
//! public constructor; `patches/wgpu-hal-30.0.1-external-framebuffer.patch`
//! adds one. This probe uses the public `Device::as_hal()` and
//! `Device::create_texture_from_hal()` APIs that already ship in wgpu 30.0.1.
//!
//! This file is a spike probe, not production code.

use std::cell::RefCell;

use bytemuck::{Pod, Zeroable};
use wasm_bindgen::prelude::*;
use wgpu::util::DeviceExt;

const MAX_VIEWS: usize = 2;
const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
const CLEAR: wgpu::Color = wgpu::Color {
    r: 0.02,
    g: 0.02,
    b: 0.05,
    a: 1.0,
};

thread_local! {
    static STATE: RefCell<Option<Probe>> = const { RefCell::new(None) };
}

fn js_err(message: impl Into<String>) -> JsValue {
    JsValue::from_str(&message.into())
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ViewUniform {
    mvp: [[f32; 4]; 4],
    tint: [f32; 4],
}

struct Scene {
    cube_pipeline: wgpu::RenderPipeline,
    grid_pipeline: wgpu::RenderPipeline,
    cube_pipeline_no_depth: wgpu::RenderPipeline,
    grid_pipeline_no_depth: wgpu::RenderPipeline,
    cube_buffer: wgpu::Buffer,
    cube_count: u32,
    grid_buffer: wgpu::Buffer,
    grid_count: u32,
    bind_groups: [wgpu::BindGroup; MAX_VIEWS],
    uniform_buffers: [wgpu::Buffer; MAX_VIEWS],
}

struct ExternalTarget {
    framebuffer: web_sys::WebGlFramebuffer,
    // Kept alive for the lifetime of the wrapped HAL texture. `destroy_texture`
    // is a no-op for external framebuffers, so wgpu never deletes the XR layer.
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    // wgpu-owned depth, attached to the external FBO by the existing HAL
    // depth-attachment path. Hardware must confirm the XR layer accepts it.
    _depth_texture: Option<wgpu::Texture>,
    depth_view: Option<wgpu::TextureView>,
    depth: bool,
    width: u32,
    height: u32,
}

struct Probe {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: String,
    format: wgpu::TextureFormat,
    scene: Scene,
    external: Option<ExternalTarget>,
    frames: u32,
}

#[wasm_bindgen]
pub async fn probe_init(canvas: web_sys::HtmlCanvasElement) -> Result<String, JsValue> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::GL,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
        .map_err(|error| js_err(format!("create_surface failed: {error:?}")))?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            ..Default::default()
        })
        .await
        .map_err(|error| js_err(format!("request_adapter failed: {error:?}")))?;
    let info = adapter.get_info();
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("wgpu-gl-xr-probe device"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter.limits(),
            ..Default::default()
        })
        .await
        .map_err(|error| js_err(format!("request_device failed: {error:?}")))?;

    // XRWebGLLayer's color attachment is an RGBA8 texture on the WebGL2
    // baseline. Keep the pipeline format fixed so the same pipeline can target
    // both a test FBO and the XR layer.
    let format = COLOR_FORMAT;
    let scene = build_scene(&device, format);
    let adapter_info = format!("{:?} · {}", info.backend, info.name);

    STATE.with(|cell| {
        *cell.borrow_mut() = Some(Probe {
            device,
            queue,
            adapter_info: adapter_info.clone(),
            format,
            scene,
            external: None,
            frames: 0,
        });
    });
    Ok(adapter_info)
}

#[wasm_bindgen]
pub fn probe_adapter_info() -> String {
    STATE.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|probe| probe.adapter_info.clone())
            .unwrap_or_else(|| "not initialised".to_string())
    })
}

/// Render `view_count` viewports into `framebuffer` in one wgpu render pass.
///
/// `viewports` is `[x, y, width, height]` per view, `projections` and
/// `view_matrices` are 16 floats (column-major) per view, and `tints` is RGBA
/// per view. The first call wraps `framebuffer` with the patched wgpu-hal
/// constructor; subsequent frames reuse the wrapper unless the FBO or size
/// changes. No wgpu surface and no blit/present are involved.
#[wasm_bindgen]
pub fn render_external(
    framebuffer: web_sys::WebGlFramebuffer,
    width: u32,
    height: u32,
    view_count: u32,
    viewports: &[f32],
    projections: &[f32],
    view_matrices: &[f32],
    tints: &[f32],
    use_depth: bool,
) -> Result<String, JsValue> {
    if width == 0 || height == 0 {
        return Err(js_err("framebuffer has zero size"));
    }
    let views = (view_count as usize).min(MAX_VIEWS);
    if views == 0 {
        return Err(js_err("no views"));
    }
    if viewports.len() < views * 4
        || projections.len() < views * 16
        || view_matrices.len() < views * 16
        || tints.len() < views * 4
    {
        return Err(js_err("view arrays are too short"));
    }

    STATE.with(|cell| {
        let mut cell = cell.borrow_mut();
        let probe = cell
            .as_mut()
            .ok_or_else(|| js_err("probe_init() has not run"))?;

        let recreate = match &probe.external {
            Some(target) => {
                target.width != width
                    || target.height != height
                    || target.depth != use_depth
                    || !same_framebuffer(&target.framebuffer, &framebuffer)
            }
            None => true,
        };
        if recreate {
            probe.external = Some(create_external_target(
                &probe.device,
                &framebuffer,
                width,
                height,
                probe.format,
                use_depth,
            )?);
        }

        // Write per-view uniforms before the pass so the bind groups are stable.
        for index in 0..views {
            let projection = &projections[index * 16..index * 16 + 16];
            let view_matrix = &view_matrices[index * 16..index * 16 + 16];
            let mvp = multiply4(&flip_projection_y(projection), view_matrix);
            let uniform = ViewUniform {
                mvp,
                tint: [
                    tints[index * 4],
                    tints[index * 4 + 1],
                    tints[index * 4 + 2],
                    tints[index * 4 + 3],
                ],
            };
            probe.queue.write_buffer(
                &probe.scene.uniform_buffers[index],
                0,
                bytemuck::bytes_of(&uniform),
            );
        }

        let mut encoder = probe
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("external-framebuffer-frame"),
            });

        {
            let target = probe
                .external
                .as_ref()
                .ok_or_else(|| js_err("external target missing"))?;
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("xr-layer-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(CLEAR),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: if use_depth {
                    target.depth_view.as_ref().map(|view| {
                        wgpu::RenderPassDepthStencilAttachment {
                            view,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(1.0),
                                store: wgpu::StoreOp::Store,
                            }),
                            stencil_ops: None,
                        }
                    })
                } else {
                    None
                },
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            for index in 0..views {
                let vp = &viewports[index * 4..index * 4 + 4];
                let x = vp[0].max(0.0);
                let y = vp[1].max(0.0);
                let w = vp[2].max(1.0);
                let h = vp[3].max(1.0);
                pass.set_viewport(x, y, w, h, 0.0, 1.0);
                pass.set_scissor_rect(x as u32, y as u32, w as u32, h as u32);

                pass.set_pipeline(if use_depth {
                    &probe.scene.grid_pipeline
                } else {
                    &probe.scene.grid_pipeline_no_depth
                });
                pass.set_bind_group(0, &probe.scene.bind_groups[index], &[]);
                pass.set_vertex_buffer(0, probe.scene.grid_buffer.slice(..));
                pass.draw(0..probe.scene.grid_count, 0..1);

                pass.set_pipeline(if use_depth {
                    &probe.scene.cube_pipeline
                } else {
                    &probe.scene.cube_pipeline_no_depth
                });
                pass.set_vertex_buffer(0, probe.scene.cube_buffer.slice(..));
                pass.draw(0..probe.scene.cube_count, 0..1);
            }
        }

        probe.queue.submit(Some(encoder.finish()));
        probe.frames += 1;

        Ok(format!(
            "external-framebuffer={}x{} format={:?} depth={} views={} frame={} target={}",
            width,
            height,
            probe.format,
            if use_depth { "depth24plus" } else { "off" },
            views,
            probe.frames,
            if recreate { "created" } else { "reused" },
        ))
    })
}

fn same_framebuffer(a: &web_sys::WebGlFramebuffer, b: &web_sys::WebGlFramebuffer) -> bool {
    js_sys::Object::is(&JsValue::from(a.clone()), &JsValue::from(b.clone()))
}

fn create_external_target(
    device: &wgpu::Device,
    framebuffer: &web_sys::WebGlFramebuffer,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    use_depth: bool,
) -> Result<ExternalTarget, JsValue> {
    let desc = wgpu::TextureDescriptor {
        label: Some("xr-layer-framebuffer"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    };

    // The patched constructor only reads mip/layer/format metadata; `usage` is
    // not stored on the HAL texture. `wgpu-core` maps `desc.usage` itself.
    let hal_desc = wgpu_hal::TextureDescriptor {
        label: None,
        size: desc.size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: desc.dimension,
        format,
        usage: wgpu::wgt::TextureUses::COLOR_TARGET,
        memory_flags: wgpu_hal::MemoryFlags::empty(),
        view_formats: Vec::new(),
    };

    let hal_texture = unsafe {
        let hal_device = device.as_hal::<wgpu_hal::gles::Api>().ok_or_else(|| {
            js_err("device is not the GLES backend; no external-framebuffer seam")
        })?;
        hal_device.texture_from_raw_framebuffer(framebuffer.clone(), &hal_desc)
    };

    let texture = unsafe {
        device.create_texture_from_hal::<wgpu_hal::gles::Api>(
            hal_texture,
            &desc,
            wgpu::TextureUses::UNINITIALIZED,
        )
    };
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

    let (depth_texture, depth_view) = if use_depth {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("external-framebuffer-depth"),
            size: desc.size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        (Some(texture), Some(view))
    } else {
        (None, None)
    };

    Ok(ExternalTarget {
        framebuffer: framebuffer.clone(),
        _texture: texture,
        view,
        _depth_texture: depth_texture,
        depth_view,
        depth: use_depth,
        width,
        height,
    })
}

fn build_scene(device: &wgpu::Device, format: wgpu::TextureFormat) -> Scene {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("probe shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("probe.wgsl").into()),
    });

    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("view uniform layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("probe pipeline layout"),
        bind_group_layouts: &[Some(&bind_group_layout)],
        immediate_size: 0,
    });

    let vertex_buffers = [Some(wgpu::VertexBufferLayout {
        array_stride: 6 * std::mem::size_of::<f32>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 3 * std::mem::size_of::<f32>() as u64,
                shader_location: 1,
            },
        ],
    })];

    let make_pipeline = |label: &str, topology: wgpu::PrimitiveTopology, use_depth: bool| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &vertex_buffers,
            },
            primitive: wgpu::PrimitiveState {
                topology,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                // A convex cube with back faces drawn first does not need depth.
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: if use_depth {
                Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                })
            } else {
                None
            },
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };

    let cube_pipeline = make_pipeline(
        "cube pipeline",
        wgpu::PrimitiveTopology::TriangleList,
        true,
    );
    let grid_pipeline = make_pipeline(
        "grid pipeline",
        wgpu::PrimitiveTopology::LineList,
        true,
    );
    let cube_pipeline_no_depth = make_pipeline(
        "cube pipeline (no depth)",
        wgpu::PrimitiveTopology::TriangleList,
        false,
    );
    let grid_pipeline_no_depth = make_pipeline(
        "grid pipeline (no depth)",
        wgpu::PrimitiveTopology::LineList,
        false,
    );

    let cube_vertices = cube_vertices();
    let grid_vertices = grid_vertices();
    let cube_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("cube vertices"),
        contents: bytemuck::cast_slice(&cube_vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let grid_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("grid vertices"),
        contents: bytemuck::cast_slice(&grid_vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });

    let uniform_buffers = std::array::from_fn(|index| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(&format!("view uniform {index}")[..]),
            size: std::mem::size_of::<ViewUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    });
    let bind_groups = std::array::from_fn(|index| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("view bind group {index}")[..]),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffers[index].as_entire_binding(),
            }],
        })
    });

    Scene {
        cube_pipeline,
        grid_pipeline,
        cube_pipeline_no_depth,
        grid_pipeline_no_depth,
        cube_buffer,
        cube_count: cube_vertices.len() as u32,
        grid_buffer,
        grid_count: grid_vertices.len() as u32,
        bind_groups,
        uniform_buffers,
    }
}

fn cube_vertices() -> Vec<[f32; 6]> {
    // World-space cube ~1.6 m in front of a local-floor eye at y=1.6, rotated
    // so three faces are visible. Back faces are emitted first; the front-most
    // faces are emitted last so no depth buffer is required.
    let center = [0.0f32, 1.15, -1.6];
    let half = 0.32f32;
    let (sy, cy) = (-25.0f32).to_radians().sin_cos();
    let (sx, cx) = (12.0f32).to_radians().sin_cos();
    let transform = |p: [f32; 3]| -> [f32; 3] {
        // Rotate Y then X, then translate.
        let x = p[0] * cy + p[2] * sy;
        let z = -p[0] * sy + p[2] * cy;
        let y = p[1] * cx - z * sx;
        let z = p[1] * sx + z * cx;
        [x + center[0], y + center[1], z + center[2]]
    };
    let corner = |x: f32, y: f32, z: f32| transform([x * half, y * half, z * half]);

    let faces: [([[f32; 3]; 4], [f32; 3]); 6] = [
        // -Z, -X, -Y first (back-facing for this camera).
        (
            [
                corner(1.0, -1.0, -1.0),
                corner(-1.0, -1.0, -1.0),
                corner(-1.0, 1.0, -1.0),
                corner(1.0, 1.0, -1.0),
            ],
            [0.20, 0.10, 0.10],
        ),
        (
            [
                corner(-1.0, -1.0, -1.0),
                corner(-1.0, -1.0, 1.0),
                corner(-1.0, 1.0, 1.0),
                corner(-1.0, 1.0, -1.0),
            ],
            [0.10, 0.20, 0.10],
        ),
        (
            [
                corner(-1.0, -1.0, -1.0),
                corner(1.0, -1.0, -1.0),
                corner(1.0, -1.0, 1.0),
                corner(-1.0, -1.0, 1.0),
            ],
            [0.10, 0.10, 0.20],
        ),
        // +Z, +X, +Y last (front-facing for this camera).
        (
            [
                corner(-1.0, -1.0, 1.0),
                corner(1.0, -1.0, 1.0),
                corner(1.0, 1.0, 1.0),
                corner(-1.0, 1.0, 1.0),
            ],
            [0.95, 0.45, 0.20],
        ),
        (
            [
                corner(1.0, -1.0, 1.0),
                corner(1.0, -1.0, -1.0),
                corner(1.0, 1.0, -1.0),
                corner(1.0, 1.0, 1.0),
            ],
            [0.30, 0.75, 0.55],
        ),
        (
            [
                corner(-1.0, 1.0, 1.0),
                corner(1.0, 1.0, 1.0),
                corner(1.0, 1.0, -1.0),
                corner(-1.0, 1.0, -1.0),
            ],
            [0.65, 0.45, 0.90],
        ),
    ];

    let mut out = Vec::with_capacity(36);
    for (corners, color) in faces {
        for index in [0usize, 1, 2, 0, 2, 3] {
            let p = corners[index];
            out.push([p[0], p[1], p[2], color[0], color[1], color[2]]);
        }
    }
    out
}

fn grid_vertices() -> Vec<[f32; 6]> {
    let mut out = Vec::new();
    let extent = 4.0f32;
    let step = 0.5f32;
    let line = [0.14, 0.17, 0.22];
    let mut value = -extent;
    while value <= extent + 0.001 {
        out.push([value, 0.0, -extent, line[0], line[1], line[2]]);
        out.push([value, 0.0, extent, line[0], line[1], line[2]]);
        out.push([-extent, 0.0, value, line[0], line[1], line[2]]);
        out.push([extent, 0.0, value, line[0], line[1], line[2]]);
        value += step;
    }
    // Axis lines: X red, Z blue.
    out.push([-extent, 0.0, 0.0, 0.55, 0.12, 0.12]);
    out.push([extent, 0.0, 0.0, 0.55, 0.12, 0.12]);
    out.push([0.0, 0.0, -extent, 0.12, 0.18, 0.55]);
    out.push([0.0, 0.0, extent, 0.12, 0.18, 0.55]);
    out
}

/// wgpu's GLES backend applies `ADJUST_COORDINATE_SPACE` (a GLSL Y flip) to
/// every render target. A `WebGLFramebuffer`, including
/// `XRWebGLLayer.framebuffer`, already uses GL's bottom-left origin, so cancel
/// the flip by negating the projection's Y row.
fn flip_projection_y(projection: &[f32]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    out.copy_from_slice(&projection[..16]);
    for index in [1usize, 5, 9, 13] {
        out[index] = -out[index];
    }
    out
}

fn multiply4(a: &[f32; 16], b: &[f32]) -> [[f32; 4]; 4] {
    let mut out = [[0.0f32; 4]; 4];
    for column in 0..4 {
        for row in 0..4 {
            let mut sum = 0.0f32;
            for k in 0..4 {
                sum += a[k * 4 + row] * b[column * 4 + k];
            }
            out[column][row] = sum;
        }
    }
    out
}
