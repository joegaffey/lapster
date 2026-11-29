//! Shared external-framebuffer wrapping for the WebXR presentation seam.
//!
//! The T3a `texture_from_raw_framebuffer` constructor lives behind the
//! `xr-external` feature because it needs the probe-local `wgpu-hal` patch.
//! Both the T3c `ExternalViewer` lab and the T3d `DriveViewer::render_xr` path
//! use this module so the caller-owned framebuffer is wrapped exactly once.

use glam::Mat4;
use wasm_bindgen::JsValue;

/// `XRWebGLLayer`'s colour attachment is RGBA8 on the WebGL2 baseline.
pub(crate) const EXTERNAL_COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Stereo XR layers expose at most one viewport per eye.
pub(crate) const MAX_EXTERNAL_VIEWS: usize = 2;

/// A wgpu texture view wrapped around a caller-owned `WebGLFramebuffer`.
///
/// The HAL never deletes a caller-owned framebuffer, so dropping this only
/// releases the wgpu wrapper.
pub(crate) struct ExternalTarget {
    framebuffer: web_sys::WebGlFramebuffer,
    // Kept alive while wgpu references the external framebuffer.
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
}

impl ExternalTarget {
    /// Ensure `slot` wraps `framebuffer` at `width` x `height`, recreating the
    /// wrapper only when the framebuffer identity or size changes.
    pub(crate) fn ensure(
        slot: &mut Option<Self>,
        device: &wgpu::Device,
        framebuffer: &web_sys::WebGlFramebuffer,
        width: u32,
        height: u32,
    ) -> Result<(), JsValue> {
        let recreate = match slot {
            Some(target) => {
                target.width != width
                    || target.height != height
                    || !same_framebuffer(&target.framebuffer, framebuffer)
            }
            None => true,
        };
        if !recreate {
            return Ok(());
        }

        let desc = wgpu::TextureDescriptor {
            label: Some("sim-render-xr-external-framebuffer"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: EXTERNAL_COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        };
        let hal_desc = wgpu_hal::TextureDescriptor {
            label: None,
            size: desc.size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: desc.dimension,
            format: EXTERNAL_COLOR_FORMAT,
            usage: wgpu::wgt::TextureUses::COLOR_TARGET,
            memory_flags: wgpu_hal::MemoryFlags::empty(),
            view_formats: Vec::new(),
        };
        let hal_texture = unsafe {
            let hal_device = device.as_hal::<wgpu_hal::gles::Api>().ok_or_else(|| {
                JsValue::from_str("device is not the GLES backend; no external-framebuffer seam")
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

        *slot = Some(Self {
            framebuffer: framebuffer.clone(),
            _texture: texture,
            view,
            width,
            height,
        });
        Ok(())
    }

    pub(crate) fn view(&self) -> &wgpu::TextureView {
        &self.view
    }
}

pub(crate) fn mat4_from_slice(slice: &[f32]) -> Mat4 {
    let mut values = [0.0f32; 16];
    values.copy_from_slice(&slice[..16]);
    Mat4::from_cols_array(&values)
}

fn same_framebuffer(a: &web_sys::WebGlFramebuffer, b: &web_sys::WebGlFramebuffer) -> bool {
    js_sys::Object::is(&JsValue::from(a.clone()), &JsValue::from(b.clone()))
}
