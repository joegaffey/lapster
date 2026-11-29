//! T3a/T3b spike: render directly into an externally-owned
//! `WebGLFramebuffer`, including `XRWebGLLayer.framebuffer`.
//!
//! wgpu-hal 30.0.1 already contains `TextureInner::ExternalFramebuffer` and the
//! GLES render pass binds it directly (no blit). The only missing piece was a
//! public constructor; `patches/wgpu-hal-30.0.1-external-framebuffer.patch`
//! adds one. This probe uses the public `Device::as_hal()` and
//! `Device::create_texture_from_hal()` APIs that already ship in wgpu 30.0.1.
//!
//! T3b keeps the same external-framebuffer seam but renders the real Mazda RX-7
//! and loop-spline track packs through it. The `?selftest=1` cube/grid scene is
//! retained unchanged.
//!
//! This file is a spike probe, not production code.

use std::cell::RefCell;

// T3c: force the production renderer crate (and its wasm-bindgen
// `ExternalViewer` exports) to be linked into this probe cdylib. The probe
// references the exported JS class from drive.ts; without this link edge Cargo
// treats the dependency as unused and wasm-bindgen drops the exports.
#[allow(unused_extern_crates)]
extern crate sim_render;

use bytemuck::{Pod, Zeroable};
use sim_asset::Pack;
use sim_types::{CarVisual, NodeTransform, RaceData, TrackMetadata, TrackVisual};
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

/// The car is placed this many metres in front of the local-floor origin, so a
/// flat camera at `[0, EYE_HEIGHT, 0]` and an XR user at the origin both see the
/// car + track ahead.
const SPAWN_DISTANCE: f32 = 6.0;
const EYE_HEIGHT: f32 = 1.4;
const LOOK_HEIGHT: f32 = 1.0;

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

/// Real-geometry vertex: presentation-space position, normal, and display
/// (sRGB-ish) colour.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SceneVertex {
    position: [f32; 3],
    normal: [f32; 3],
    color: [f32; 3],
}

struct DrawRange {
    first_index: u32,
    index_count: u32,
}

struct RealScene {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    ranges: Vec<DrawRange>,
    vertices: u32,
    triangles: u32,
    info: String,
}

struct Scene {
    cube_pipeline: wgpu::RenderPipeline,
    grid_pipeline: wgpu::RenderPipeline,
    cube_pipeline_no_depth: wgpu::RenderPipeline,
    grid_pipeline_no_depth: wgpu::RenderPipeline,
    scene_pipeline: wgpu::RenderPipeline,
    scene_pipeline_no_depth: wgpu::RenderPipeline,
    cube_buffer: wgpu::Buffer,
    cube_count: u32,
    grid_buffer: wgpu::Buffer,
    grid_count: u32,
    bind_groups: [wgpu::BindGroup; MAX_VIEWS],
    uniform_buffers: [wgpu::Buffer; MAX_VIEWS],
    real: Option<RealScene>,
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

#[derive(Clone, Copy)]
enum Mode {
    Probe,
    Real,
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

/// Load the real car and track packs and build one vertex/index buffer pair in
/// presentation space. Returns a JSON info string (counts, placement, camera).
#[wasm_bindgen]
pub fn probe_load_scene(car_bytes: &[u8], track_bytes: &[u8]) -> Result<String, JsValue> {
    if car_bytes.is_empty() || track_bytes.is_empty() {
        return Err(js_err("empty car or track pack bytes"));
    }
    let car_pack =
        Pack::from_bytes(car_bytes).map_err(|error| js_err(format!("car pack: {error}")))?;
    let track_pack =
        Pack::from_bytes(track_bytes).map_err(|error| js_err(format!("track pack: {error}")))?;
    let car = car_pack
        .car_visual_owned()
        .map_err(|error| js_err(format!("car visual: {error}")))?;
    let track = track_pack
        .track_visual_owned()
        .map_err(|error| js_err(format!("track visual: {error}")))?;
    let metadata = track_pack
        .track_metadata_owned()
        .map_err(|error| js_err(format!("track metadata: {error}")))?;
    let race = track_pack
        .track_race_owned()
        .map_err(|error| js_err(format!("track race: {error}")))?;
    if track.meshes.len() != track.mesh_buffers.len() {
        return Err(js_err(format!(
            "track visual has {} mesh refs but {} mesh buffers",
            track.meshes.len(),
            track.mesh_buffers.len()
        )));
    }
    let placement = choose_placement(&metadata, race.as_ref())?;

    STATE.with(|cell| {
        let mut cell = cell.borrow_mut();
        let probe = cell
            .as_mut()
            .ok_or_else(|| js_err("probe_init() has not run"))?;
        let real = build_real_scene(&probe.device, &car, &track, &placement)?;
        let info = real.info.clone();
        probe.scene.real = Some(real);
        Ok(info)
    })
}

#[wasm_bindgen]
pub fn probe_scene_info() -> String {
    STATE.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|probe| probe.scene.real.as_ref())
            .map(|real| real.info.clone())
            .unwrap_or_else(|| "{}".to_string())
    })
}

/// Render `view_count` viewports into `framebuffer` in one wgpu render pass.
///
/// `viewports` is `[x, y, width, height]` per view, `projections` and
/// `view_matrices` are 16 floats (column-major) per view, and `tints` is RGBA
/// per view. The first call wraps `framebuffer` with the patched wgpu-hal
/// constructor; subsequent frames reuse the wrapper unless the FBO or size
/// changes. No wgpu surface and no blit/present are involved. Draws the cube +
/// grid self-test scene.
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
    render_frame(
        framebuffer,
        width,
        height,
        view_count,
        viewports,
        projections,
        view_matrices,
        tints,
        use_depth,
        Mode::Probe,
    )
}

/// Render the real car + track scene through the same external-FBO seam. The
/// geometry is already in presentation space, so `mvp = projection * view`.
#[wasm_bindgen]
pub fn render_scene(
    framebuffer: web_sys::WebGlFramebuffer,
    width: u32,
    height: u32,
    view_count: u32,
    viewports: &[f32],
    projections: &[f32],
    view_matrices: &[f32],
    use_depth: bool,
) -> Result<String, JsValue> {
    render_frame(
        framebuffer,
        width,
        height,
        view_count,
        viewports,
        projections,
        view_matrices,
        &[],
        use_depth,
        Mode::Real,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_frame(
    framebuffer: web_sys::WebGlFramebuffer,
    width: u32,
    height: u32,
    view_count: u32,
    viewports: &[f32],
    projections: &[f32],
    view_matrices: &[f32],
    tints: &[f32],
    use_depth: bool,
    mode: Mode,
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
    {
        return Err(js_err("view arrays are too short"));
    }
    if matches!(mode, Mode::Probe) && tints.len() < views * 4 {
        return Err(js_err("tint array is too short"));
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
            let tint = match mode {
                Mode::Probe => [
                    tints[index * 4],
                    tints[index * 4 + 1],
                    tints[index * 4 + 2],
                    tints[index * 4 + 3],
                ],
                Mode::Real => [1.0, 1.0, 1.0, 1.0],
            };
            let uniform = ViewUniform { mvp, tint };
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

        let draw_count;
        {
            let target = probe
                .external
                .as_ref()
                .ok_or_else(|| js_err("external target missing"))?;
            let scene = &probe.scene;
            let real = match mode {
                Mode::Real => Some(
                    scene
                        .real
                        .as_ref()
                        .ok_or_else(|| js_err("probe_load_scene() has not run"))?,
                ),
                Mode::Probe => None,
            };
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
                pass.set_bind_group(0, &scene.bind_groups[index], &[]);

                match (mode, real) {
                    (Mode::Probe, _) => {
                        pass.set_pipeline(if use_depth {
                            &scene.grid_pipeline
                        } else {
                            &scene.grid_pipeline_no_depth
                        });
                        pass.set_vertex_buffer(0, scene.grid_buffer.slice(..));
                        pass.draw(0..scene.grid_count, 0..1);

                        pass.set_pipeline(if use_depth {
                            &scene.cube_pipeline
                        } else {
                            &scene.cube_pipeline_no_depth
                        });
                        pass.set_vertex_buffer(0, scene.cube_buffer.slice(..));
                        pass.draw(0..scene.cube_count, 0..1);
                    }
                    (Mode::Real, Some(real)) => {
                        pass.set_pipeline(if use_depth {
                            &scene.scene_pipeline
                        } else {
                            &scene.scene_pipeline_no_depth
                        });
                        pass.set_vertex_buffer(0, real.vertex_buffer.slice(..));
                        pass.set_index_buffer(
                            real.index_buffer.slice(..),
                            wgpu::IndexFormat::Uint32,
                        );
                        for range in &real.ranges {
                            pass.draw_indexed(
                                range.first_index..range.first_index + range.index_count,
                                0,
                                0..1,
                            );
                        }
                    }
                    (Mode::Real, None) => unreachable!(),
                }
            }
            draw_count = if let Some(real) = real {
                real.ranges.len() * views
            } else {
                views * 2
            };
        }

        probe.queue.submit(Some(encoder.finish()));
        probe.frames += 1;

        match mode {
            Mode::Probe => Ok(format!(
                "external-framebuffer={}x{} format={:?} depth={} views={} frame={} target={} draws={}",
                width,
                height,
                probe.format,
                if use_depth { "depth24plus" } else { "off" },
                views,
                probe.frames,
                if recreate { "created" } else { "reused" },
                draw_count,
            )),
            Mode::Real => {
                let real = probe
                    .scene
                    .real
                    .as_ref()
                    .ok_or_else(|| js_err("real scene missing"))?;
                Ok(format!(
                    "external-framebuffer={}x{} format={:?} depth={} views={} frame={} target={} draws={} triangles={} vertices={}",
                    width,
                    height,
                    probe.format,
                    if use_depth { "depth24plus" } else { "off" },
                    views,
                    probe.frames,
                    if recreate { "created" } else { "reused" },
                    draw_count,
                    real.triangles * views as u32,
                    real.vertices,
                ))
            }
        }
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
    let scene_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("real scene shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("scene.wgsl").into()),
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

    let scene_vertex_buffers = [Some(wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<SceneVertex>() as u64,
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
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 6 * std::mem::size_of::<f32>() as u64,
                shader_location: 2,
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

    let make_scene_pipeline = |label: &str, use_depth: bool| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &scene_shader,
                entry_point: Some("vs_scene"),
                compilation_options: Default::default(),
                buffers: &scene_vertex_buffers,
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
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
                module: &scene_shader,
                entry_point: Some("fs_scene"),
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

    let cube_pipeline = make_pipeline("cube pipeline", wgpu::PrimitiveTopology::TriangleList, true);
    let grid_pipeline = make_pipeline("grid pipeline", wgpu::PrimitiveTopology::LineList, true);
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
    let scene_pipeline = make_scene_pipeline("real scene pipeline", true);
    let scene_pipeline_no_depth = make_scene_pipeline("real scene pipeline (no depth)", false);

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
        scene_pipeline,
        scene_pipeline_no_depth,
        cube_buffer,
        cube_count: cube_vertices.len() as u32,
        grid_buffer,
        grid_count: grid_vertices.len() as u32,
        bind_groups,
        uniform_buffers,
        real: None,
    }
}

#[derive(Clone, Copy)]
struct Placement {
    origin: [f32; 3],
    presentation_yaw: f32,
    grid_yaw: f32,
    distance: f32,
}

impl Placement {
    fn present_track_point(&self, p: [f32; 3]) -> [f32; 3] {
        let local = [
            p[0] - self.origin[0],
            p[1] - self.origin[1],
            p[2] - self.origin[2],
        ];
        let rotated = rot_y(self.presentation_yaw, local);
        [rotated[0], rotated[1], rotated[2] - self.distance]
    }

    fn present_track_dir(&self, v: [f32; 3]) -> [f32; 3] {
        rot_y(self.presentation_yaw, v)
    }

    fn present_car_point(&self, p: [f32; 3]) -> [f32; 3] {
        let grid = rot_y(self.grid_yaw, p);
        let rotated = rot_y(self.presentation_yaw, grid);
        [rotated[0], rotated[1], rotated[2] - self.distance]
    }

    fn present_car_dir(&self, v: [f32; 3]) -> [f32; 3] {
        rot_y(self.presentation_yaw, rot_y(self.grid_yaw, v))
    }
}

fn choose_placement(
    metadata: &TrackMetadata,
    race: Option<&RaceData>,
) -> Result<Placement, JsValue> {
    let (position, rotation) = match race {
        Some(race) => match race.grid.first() {
            Some(grid) => (grid.position, grid.rotation_xyzw),
            None => (race.start_finish.position, race.start_finish.rotation_xyzw),
        },
        None => match metadata.spawns.first() {
            Some(spawn) => (spawn.position, spawn.rotation_xyzw),
            None => ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]),
        },
    };
    let grid_yaw = yaw_from_quat(rotation);
    let forward = rot_y(grid_yaw, [0.0, 0.0, -1.0]);
    // Rotate the track so the car's forward direction maps to world -Z.
    let presentation_yaw = std::f32::consts::FRAC_PI_2 + forward[2].atan2(forward[0]);
    Ok(Placement {
        origin: [position[0], 0.0, position[2]],
        presentation_yaw,
        grid_yaw,
        distance: SPAWN_DISTANCE,
    })
}

fn build_real_scene(
    device: &wgpu::Device,
    car: &CarVisual,
    track: &TrackVisual,
    placement: &Placement,
) -> Result<RealScene, JsValue> {
    let mut vertices: Vec<SceneVertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut ranges: Vec<DrawRange> = Vec::new();
    let mut triangles = 0u32;
    let mut source_meshes = 0u32;

    // Track meshes are already in track world space. `meshes` and
    // `mesh_buffers` are parallel arrays.
    for (mesh_ref, buffers) in track.meshes.iter().zip(track.mesh_buffers.iter()) {
        let material_color = track_material_color(track, mesh_ref.material as usize);
        if let Some(range) = append_mesh(
            &mut vertices,
            &mut indices,
            buffers,
            &mesh_ref.name,
            |p| placement.present_track_point(p),
            |n| placement.present_track_dir(n),
            |_| material_color,
            &mut triangles,
        )? {
            ranges.push(range);
            source_meshes += 1;
        }
    }

    // Car meshes are in car-local space. Wheels get their wheel transform; every
    // other mesh gets the body transform (identity in this pack).
    let car_transforms = car_mesh_transforms(car);
    for (index, (mesh_ref, buffers)) in car.meshes.iter().zip(car.mesh_buffers.iter()).enumerate() {
        let transform = car_transforms.get(index).copied().unwrap_or(car.body);
        let fallback = car_material_color(car, mesh_ref.material as usize);
        let node = transform;
        if let Some(range) = append_mesh(
            &mut vertices,
            &mut indices,
            buffers,
            &mesh_ref.name,
            |p| placement.present_car_point(apply_node(&node, p)),
            |n| placement.present_car_dir(rotate_node_normal(&node, n)),
            |vi| {
                buffers.colors.get(vi).map_or(fallback, |c| {
                    [
                        linear_to_srgb(c[0]),
                        linear_to_srgb(c[1]),
                        linear_to_srgb(c[2]),
                    ]
                })
            },
            &mut triangles,
        )? {
            ranges.push(range);
            source_meshes += 1;
        }
    }

    if vertices.is_empty() || indices.is_empty() {
        return Err(js_err("real scene built no geometry"));
    }

    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("real scene vertices"),
        contents: bytemuck::cast_slice(&vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("real scene indices"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    });

    let car_position = placement.present_car_point([0.0, 0.0, 0.0]);
    let car_forward = placement.present_car_dir([0.0, 0.0, -1.0]);
    let info = format!(
        concat!(
            "{{\"vertices\":{},\"triangles\":{},\"sourceMeshes\":{},",
            "\"drawsPerView\":{},\"spawnDistance\":{:.3},",
            "\"eye\":[{:.3},{:.3},{:.3}],",
            "\"target\":[{:.3},{:.3},{:.3}],",
            "\"carPosition\":[{:.3},{:.3},{:.3}],",
            "\"carForward\":[{:.3},{:.3},{:.3}]}}"
        ),
        vertices.len(),
        triangles,
        source_meshes,
        ranges.len(),
        SPAWN_DISTANCE,
        0.0,
        EYE_HEIGHT,
        0.0,
        0.0,
        LOOK_HEIGHT,
        -SPAWN_DISTANCE,
        car_position[0],
        car_position[1],
        car_position[2],
        car_forward[0],
        car_forward[1],
        car_forward[2],
    );

    Ok(RealScene {
        vertex_buffer,
        index_buffer,
        vertices: vertices.len() as u32,
        triangles,
        ranges,
        info,
    })
}

#[allow(clippy::too_many_arguments)]
fn append_mesh<F, G, C>(
    vertices: &mut Vec<SceneVertex>,
    indices: &mut Vec<u32>,
    buffers: &sim_types::MeshBuffers,
    name: &str,
    point: F,
    normal: G,
    color: C,
    triangles: &mut u32,
) -> Result<Option<DrawRange>, JsValue>
where
    F: Fn([f32; 3]) -> [f32; 3],
    G: Fn([f32; 3]) -> [f32; 3],
    C: Fn(usize) -> [f32; 3],
{
    if buffers.positions.is_empty() || buffers.indices.is_empty() {
        return Ok(None);
    }
    let base = vertices.len() as u32;
    for (index, position) in buffers.positions.iter().enumerate() {
        let raw_normal = buffers
            .normals
            .get(index)
            .copied()
            .unwrap_or([0.0, 1.0, 0.0]);
        vertices.push(SceneVertex {
            position: point(*position),
            normal: normalize(normal(raw_normal)),
            color: color(index),
        });
    }
    let index_count = buffers.indices.len() as u32;
    for index in &buffers.indices {
        if *index as usize >= buffers.positions.len() {
            return Err(js_err(format!(
                "mesh {name} index {index} is outside {} vertices",
                buffers.positions.len()
            )));
        }
        indices.push(base + *index);
    }
    let first_index = indices.len() as u32 - index_count;
    let mesh_triangles = index_count / 3;
    *triangles += mesh_triangles;
    Ok(Some(DrawRange {
        first_index,
        index_count,
    }))
}

fn car_mesh_transforms(car: &CarVisual) -> Vec<NodeTransform> {
    let mut transforms = vec![car.body; car.meshes.len()];
    for wheel in &car.wheels {
        if let Some(slot) = transforms.get_mut(wheel.mesh as usize) {
            *slot = wheel.transform;
        }
    }
    transforms
}

fn apply_node(transform: &NodeTransform, point: [f32; 3]) -> [f32; 3] {
    let scaled = [
        point[0] * transform.scale[0],
        point[1] * transform.scale[1],
        point[2] * transform.scale[2],
    ];
    let rotated = quat_rotate(transform.rotation_xyzw, scaled);
    [
        rotated[0] + transform.translation[0],
        rotated[1] + transform.translation[1],
        rotated[2] + transform.translation[2],
    ]
}

fn rotate_node_normal(transform: &NodeTransform, normal: [f32; 3]) -> [f32; 3] {
    quat_rotate(transform.rotation_xyzw, normal)
}

fn track_material_color(visual: &TrackVisual, index: usize) -> [f32; 3] {
    let name = visual
        .materials
        .get(index)
        .map(|material| material.name.to_ascii_lowercase())
        .unwrap_or_default();
    if name.contains("asphalt") {
        [0.22, 0.22, 0.24]
    } else if name.contains("dirt") {
        [0.45, 0.35, 0.24]
    } else if name.contains("kerb_white") {
        [0.88, 0.88, 0.85]
    } else if name.contains("kerb_red") {
        [0.80, 0.13, 0.13]
    } else if name.contains("wall") {
        [0.62, 0.62, 0.65]
    } else if name.contains("racing_line") {
        [0.92, 0.92, 0.92]
    } else if name.contains("concrete") || name.contains("block") {
        [0.65, 0.64, 0.62]
    } else if name.contains("tire_blue") {
        [0.15, 0.35, 0.85]
    } else if name.contains("tire_white") {
        [0.92, 0.92, 0.92]
    } else if name.contains("tree_foliage_light") {
        [0.34, 0.58, 0.20]
    } else if name.contains("tree_foliage_gold") {
        [0.55, 0.45, 0.12]
    } else if name.contains("tree_foliage_deep") {
        [0.09, 0.30, 0.12]
    } else if name.contains("tree_foliage") {
        [0.16, 0.42, 0.16]
    } else if name.contains("tree_trunk") {
        [0.38, 0.26, 0.15]
    } else if name.contains("grass") {
        [0.21, 0.45, 0.18]
    } else {
        hash_color(index as u32)
    }
}

fn car_material_color(visual: &CarVisual, index: usize) -> [f32; 3] {
    visual
        .materials
        .get(index)
        .map(|material| {
            [
                linear_to_srgb(material.base_color[0]),
                linear_to_srgb(material.base_color[1]),
                linear_to_srgb(material.base_color[2]),
            ]
        })
        .unwrap_or([0.7, 0.7, 0.7])
}

fn hash_color(seed: u32) -> [f32; 3] {
    let hash = seed.wrapping_mul(2_654_435_761);
    [
        0.25 + ((hash & 0xff) as f32 / 255.0) * 0.5,
        0.25 + (((hash >> 8) & 0xff) as f32 / 255.0) * 0.5,
        0.25 + (((hash >> 16) & 0xff) as f32 / 255.0) * 0.5,
    ]
}

fn linear_to_srgb(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.003_130_8 {
        12.92 * value
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

fn yaw_from_quat(quat: [f32; 4]) -> f32 {
    let [x, y, z, w] = quat;
    (2.0 * (w * y + x * z)).atan2(1.0 - 2.0 * (y * y + z * z))
}

fn quat_rotate(quat: [f32; 4], vector: [f32; 3]) -> [f32; 3] {
    let (x, y, z, w) = (quat[0], quat[1], quat[2], quat[3]);
    let (vx, vy, vz) = (vector[0], vector[1], vector[2]);
    let tx = 2.0 * (y * vz - z * vy);
    let ty = 2.0 * (z * vx - x * vz);
    let tz = 2.0 * (x * vy - y * vx);
    [
        vx + w * tx + (y * tz - z * ty),
        vy + w * ty + (z * tx - x * tz),
        vz + w * tz + (x * ty - y * tx),
    ]
}

fn rot_y(angle: f32, vector: [f32; 3]) -> [f32; 3] {
    let (sin, cos) = angle.sin_cos();
    [
        vector[0] * cos + vector[2] * sin,
        vector[1],
        -vector[0] * sin + vector[2] * cos,
    ]
}

fn normalize(vector: [f32; 3]) -> [f32; 3] {
    let length = (vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]).sqrt();
    if length > 1e-6 {
        [vector[0] / length, vector[1] / length, vector[2] / length]
    } else {
        [0.0, 1.0, 0.0]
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
