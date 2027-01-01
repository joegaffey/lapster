//! T3e spike: one owner for the two Drive render backends.
//!
//! A single [`DriveViewer`](crate::DriveViewer) now owns a [`RendererSet`]: the
//! flat WebGPU/WebGL surface renderer and the external GLES/XR renderer, with
//! exactly one *presentation* active at a time. The viewer keeps one copy of
//! the cockpit camera, dial offsets, grass settings, body/racing-line
//! visibility and presentation settings; mutating methods fan those values out
//! to both renderers so the XR pass draws the same state as the flat pass
//! without the page mirroring a second full viewer.
//!
//! The backends are intentionally *not* unified. The flat path still uses
//! `Renderer::new` (WebGPU where available), and the XR path still uses
//! `Renderer::new_external` (WebGL2 + `XRWebGLLayer.framebuffer`). This type
//! only routes scene/display state and picks which backend presents.

use crate::camera::Camera;
use crate::particles::ParticleInstance;
use crate::renderer::{CarShadowMode, ExternalView, PassStats, Renderer};
use crate::scene::{LineVertex, SceneTexture};
use crate::tuning::{ParticleRenderTuning, ShadowTuning, SkyTuning, TerrainTuning};
use glam::Mat4;
use wasm_bindgen::prelude::*;

/// Which backend owns the current frame. Only one presentation is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentationTarget {
    /// Flat canvas surface (WebGPU where available, WebGL2 fallback).
    Flat,
    /// External GLES/XR framebuffer supplied by `DriveViewer::render_xr`.
    External,
}

impl PresentationTarget {
    /// Map a user-facing presentation name to a target. `"external"` and
    /// `"xr"` (case-insensitive) select the external backend; every other value
    /// selects the flat surface.
    pub(crate) fn parse(value: &str) -> Self {
        if value.eq_ignore_ascii_case("external") || value.eq_ignore_ascii_case("xr") {
            Self::External
        } else {
            Self::Flat
        }
    }
}

/// Fan a mutating call out to every renderer in the set.
macro_rules! fan_out {
    ($self:ident, $method:ident $(, $arg:expr)*) => {{
        if let Some(renderer) = $self.flat.as_mut() {
            renderer.$method($($arg),*);
        }
        if let Some(renderer) = $self.external.as_mut() {
            renderer.$method($($arg),*);
        }
    }};
}

/// Fan a value-returning call out to every renderer and return the flat
/// result when present, otherwise the external result. Both backends are built
/// from the same tuning and kept in sync, so the value is equivalent.
macro_rules! fan_out_value {
    ($self:ident, $method:ident $(, $arg:expr)*) => {{
        let mut result = None;
        if let Some(renderer) = $self.flat.as_mut() {
            result = Some(renderer.$method($($arg),*));
        }
        if let Some(renderer) = $self.external.as_mut() {
            let value = renderer.$method($($arg),*);
            result.get_or_insert(value);
        }
        result.expect("renderer set is empty")
    }};
}

/// The subset of mesh operations used by the shared rig/decal helpers so they
/// can target either a single [`Renderer`] (track/garage viewers) or a
/// [`RendererSet`] (the Drive viewer).
pub(crate) trait MeshSink {
    fn set_mesh_visible(&mut self, index: usize, visible: bool);
    fn set_mesh_model(&mut self, index: usize, model: Mat4);
    fn set_mesh_emissive(&mut self, index: usize, emissive: [f32; 3]);
    fn set_mesh_alpha(&mut self, index: usize, alpha: f32);
    #[allow(clippy::too_many_arguments)]
    fn set_shadow_decal(
        &mut self,
        index: usize,
        base: [f32; 3],
        normal: [f32; 3],
        yaw: f32,
        width: f32,
        length: f32,
        light: [f32; 3],
        height: f32,
    );
    fn sun_direction(&self) -> [f32; 3];
}

impl MeshSink for Renderer {
    fn set_mesh_visible(&mut self, index: usize, visible: bool) {
        Renderer::set_mesh_visible(self, index, visible);
    }
    fn set_mesh_model(&mut self, index: usize, model: Mat4) {
        Renderer::set_mesh_model(self, index, model);
    }
    fn set_mesh_emissive(&mut self, index: usize, emissive: [f32; 3]) {
        Renderer::set_mesh_emissive(self, index, emissive);
    }
    fn set_mesh_alpha(&mut self, index: usize, alpha: f32) {
        Renderer::set_mesh_alpha(self, index, alpha);
    }
    #[allow(clippy::too_many_arguments)]
    fn set_shadow_decal(
        &mut self,
        index: usize,
        base: [f32; 3],
        normal: [f32; 3],
        yaw: f32,
        width: f32,
        length: f32,
        light: [f32; 3],
        height: f32,
    ) {
        Renderer::set_shadow_decal(self, index, base, normal, yaw, width, length, light, height);
    }
    fn sun_direction(&self) -> [f32; 3] {
        Renderer::sun_direction(self)
    }
}

/// Pure presentation selection: which backends a set owns and which one is
/// active.
///
/// Kept separate from [`RendererSet`] so the selection and render-gating rules
/// can be exercised by native tests without constructing a GPU renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PresentationSelection {
    has_flat: bool,
    has_external: bool,
    active: PresentationTarget,
}

impl PresentationSelection {
    fn new(has_flat: bool, has_external: bool, active: PresentationTarget) -> Self {
        Self {
            has_flat,
            has_external,
            active,
        }
    }

    fn active(&self) -> PresentationTarget {
        self.active
    }

    fn set_active(&mut self, target: PresentationTarget) {
        // Ignore a request for a backend this set does not own.
        match target {
            PresentationTarget::Flat if !self.has_flat => {}
            PresentationTarget::External if !self.has_external => {}
            _ => self.active = target,
        }
    }

    fn has_flat(&self) -> bool {
        self.has_flat
    }

    fn has_external(&self) -> bool {
        self.has_external
    }

    /// Record that an external backend has been attached. Returns `false` when
    /// one is already owned, so attaching is idempotent. A set that also owns a
    /// flat backend keeps the flat presentation active.
    fn attach_external(&mut self) -> bool {
        if self.has_external {
            return false;
        }
        self.has_external = true;
        if !self.has_flat {
            self.active = PresentationTarget::External;
        }
        true
    }

    /// `render` only draws the flat surface while it is the active target; XR
    /// frames are encoded by the caller through `render_external`.
    fn renders_flat(&self) -> bool {
        self.active == PresentationTarget::Flat
    }
}

/// Both Drive render backends plus the active presentation target.
///
/// Construct with [`RendererSet::flat`], [`RendererSet::external`] or
/// [`RendererSet::dual`]. A set always contains at least one renderer.
pub(crate) struct RendererSet {
    flat: Option<Renderer>,
    external: Option<Renderer>,
    selection: PresentationSelection,
}

#[allow(dead_code)] // T3e seam: some paths are only reached from the xr-external build.
impl RendererSet {
    /// Flat-only set (the current production `DriveViewer::create` path).
    pub fn flat(renderer: Renderer) -> Self {
        Self {
            flat: Some(renderer),
            external: None,
            selection: PresentationSelection::new(true, false, PresentationTarget::Flat),
        }
    }

    /// External-only set (the current `DriveViewer::create_external` path).
    pub fn external(renderer: Renderer) -> Self {
        Self {
            flat: None,
            external: Some(renderer),
            selection: PresentationSelection::new(false, true, PresentationTarget::External),
        }
    }

    /// Dual set: flat and external renderers share one owner. Starts on the
    /// flat presentation; call [`RendererSet::set_active`] to switch.
    pub fn dual(flat: Renderer, external: Renderer) -> Self {
        Self {
            flat: Some(flat),
            external: Some(external),
            selection: PresentationSelection::new(true, true, PresentationTarget::Flat),
        }
    }

    /// Attach an external/XR renderer after construction.
    ///
    /// The flat presentation stays active by default, so a viewer can boot
    /// flat-only and only switch to XR once the caller selects it. Attaching
    /// when an external renderer is already owned is an error; callers that
    /// want idempotent setup should check [`Self::has_external`] first.
    pub fn attach_external(&mut self, renderer: Renderer) -> Result<(), JsValue> {
        if self.external.is_some() {
            return Err(JsValue::from_str("external renderer is already attached"));
        }
        self.external = Some(renderer);
        self.selection.attach_external();
        Ok(())
    }

    pub fn active(&self) -> PresentationTarget {
        self.selection.active()
    }

    pub fn set_active(&mut self, target: PresentationTarget) {
        self.selection.set_active(target);
    }

    pub fn has_flat(&self) -> bool {
        self.selection.has_flat()
    }

    pub fn has_external(&self) -> bool {
        self.selection.has_external()
    }

    fn primary(&self) -> &Renderer {
        self.flat
            .as_ref()
            .or(self.external.as_ref())
            .expect("renderer set is empty")
    }

    // ---- presentation -----------------------------------------------------

    /// Render the active presentation. The flat surface only draws while it is
    /// the active target; XR frames are encoded by [`Self::render_external`].
    pub fn render(&mut self) -> Result<(), JsValue> {
        if !self.selection.renders_flat() {
            return Ok(());
        }
        match self.flat.as_mut() {
            Some(renderer) => renderer.render(),
            None => Ok(()),
        }
    }

    /// Encode one external/XR frame into the caller-owned colour view.
    pub fn render_external(
        &mut self,
        color_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        views: &[ExternalView],
        use_grass: bool,
    ) -> Result<PassStats, JsValue> {
        self.external
            .as_mut()
            .ok_or_else(|| JsValue::from_str("render_external requires an external renderer"))?
            .render_external(color_view, width, height, views, use_grass)
    }

    /// The device the XR colour view must be created against. Prefers the
    /// external device so `render_xr` can wrap the `XRWebGLLayer` framebuffer.
    pub fn device(&self) -> &wgpu::Device {
        self.external
            .as_ref()
            .or(self.flat.as_ref())
            .expect("renderer set is empty")
            .device()
    }

    pub fn external_mode(&self) -> bool {
        self.external.is_some()
    }

    pub fn external_state(&self) -> String {
        self.external
            .as_ref()
            .map(Renderer::external_state)
            .unwrap_or_else(|| "external=off".to_string())
    }

    /// T3d pause hook: only the flat surface is pausable.
    pub fn set_present_enabled(&mut self, enabled: bool) {
        if let Some(renderer) = self.flat.as_mut() {
            renderer.set_present_enabled(enabled);
        }
    }

    /// XR presentation wants the outline/toon pass off, but the flat path keeps
    /// it on. Target the external renderer only.
    pub fn set_external_outline_enabled(&mut self, enabled: bool) {
        if let Some(renderer) = self.external.as_mut() {
            renderer.set_outline_enabled(enabled);
        }
    }

    /// XR presentation hides the static debug line geometry; the flat path is
    /// untouched.
    pub fn set_external_lines_visible(&mut self, visible: bool) {
        if let Some(renderer) = self.external.as_mut() {
            renderer.set_lines_visible(visible);
        }
    }

    /// T3e spike-only: upload the cockpit overlay texture to the external
    /// renderer only. The flat WebGPU backend keeps no overlay resources.
    pub fn set_xr_overlay_texture(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), JsValue> {
        match self.external.as_mut() {
            Some(renderer) => renderer.set_xr_overlay_texture(width, height, rgba),
            None => Ok(()),
        }
    }

    /// T3e spike-only: toggle the external/XR cockpit overlay.
    pub fn set_xr_overlay_visible(&mut self, visible: bool) {
        if let Some(renderer) = self.external.as_mut() {
            renderer.set_xr_overlay_visible(visible);
        }
    }

    /// T3e spike-only: place the external/XR overlay with a car-local world
    /// transform. The flat WebGPU backend ignores it.
    pub fn set_xr_overlay_transform(&mut self, model: Mat4) {
        if let Some(renderer) = self.external.as_mut() {
            renderer.set_xr_overlay_transform(model);
        }
    }

    // ---- shared scene / display state (fanned out to both backends) -------

    pub fn resize(&mut self, width: f32, height: f32) {
        fan_out!(self, resize, width, height);
    }

    pub fn set_mesh_visible(&mut self, index: usize, visible: bool) {
        fan_out!(self, set_mesh_visible, index, visible);
    }

    pub fn set_mesh_model(&mut self, index: usize, model: Mat4) {
        fan_out!(self, set_mesh_model, index, model);
    }

    pub fn set_mesh_texture(&mut self, index: usize, texture: &SceneTexture) {
        fan_out!(self, set_mesh_texture, index, texture);
    }

    pub fn set_mesh_emissive(&mut self, index: usize, emissive: [f32; 3]) {
        fan_out!(self, set_mesh_emissive, index, emissive);
    }

    pub fn set_mesh_alpha(&mut self, index: usize, alpha: f32) {
        fan_out!(self, set_mesh_alpha, index, alpha);
    }

    pub fn set_camera(&mut self, camera: Camera) {
        fan_out!(self, set_camera, camera);
    }

    pub fn set_depth_range(&mut self, near: f32, far: f32) {
        fan_out!(self, set_depth_range, near, far);
    }

    pub fn set_particles(&mut self, instances: &[ParticleInstance]) {
        fan_out!(self, set_particles, instances);
    }

    pub fn set_grass_center_xz(&mut self, x: f32, z: f32) {
        fan_out!(self, set_grass_center_xz, x, z);
    }

    pub fn set_grass_texture_enabled(&mut self, enabled: bool) {
        fan_out!(self, set_grass_texture_enabled, enabled);
    }

    pub fn set_grass_shader_enabled(&mut self, enabled: bool) {
        fan_out!(self, set_grass_shader_enabled, enabled);
    }

    pub fn set_grass_density(&mut self, density: f32) {
        fan_out!(self, set_grass_density, density);
    }

    pub fn set_grass_distance(&mut self, distance: f32) {
        fan_out!(self, set_grass_distance, distance);
    }

    pub fn set_lines_visible(&mut self, visible: bool) {
        fan_out!(self, set_lines_visible, visible);
    }

    pub fn set_debug_lines(&mut self, lines: &[LineVertex]) {
        fan_out!(self, set_debug_lines, lines);
    }

    pub fn set_debug_lines_visible(&mut self, visible: bool) {
        fan_out!(self, set_debug_lines_visible, visible);
    }

    pub fn set_outline_enabled(&mut self, enabled: bool) {
        fan_out!(self, set_outline_enabled, enabled);
    }

    pub fn set_shadow_focus(&mut self, focus: [f32; 3], extent: f32) {
        fan_out!(self, set_shadow_focus, focus, extent);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_shadow_decal(
        &mut self,
        index: usize,
        base: [f32; 3],
        normal: [f32; 3],
        yaw: f32,
        width: f32,
        length: f32,
        light: [f32; 3],
        height: f32,
    ) {
        fan_out!(
            self,
            set_shadow_decal,
            index,
            base,
            normal,
            yaw,
            width,
            length,
            light,
            height
        );
    }

    pub fn set_shadow_tuning(&mut self, tuning: &ShadowTuning) {
        fan_out!(self, set_shadow_tuning, tuning);
    }

    pub fn set_particle_render_tuning(&mut self, tuning: &ParticleRenderTuning) {
        fan_out!(self, set_particle_render_tuning, tuning);
    }

    pub fn set_terrain_tuning(&mut self, tuning: &TerrainTuning) {
        fan_out!(self, set_terrain_tuning, tuning);
    }

    pub fn set_sky_tuning(&mut self, tuning: &SkyTuning) {
        fan_out!(self, set_sky_tuning, tuning);
    }

    pub fn sky_tuning(&mut self) -> SkyTuning {
        fan_out_value!(self, sky_tuning)
    }

    pub fn set_baked_region(&mut self, center: [f32; 3], half_extent: f32, ground_y: f32) {
        fan_out!(self, set_baked_region, center, half_extent, ground_y);
    }

    pub fn set_shadows_enabled(&mut self, enabled: bool) {
        fan_out!(self, set_shadows_enabled, enabled);
    }

    pub fn set_car_shadow_mode(&mut self, mode: CarShadowMode, dynamic_supported: bool) {
        fan_out!(self, set_car_shadow_mode, mode, dynamic_supported);
    }

    pub fn set_environment_shadow_mode(&mut self, mode: crate::renderer::EnvironmentShadowMode) {
        fan_out!(self, set_environment_shadow_mode, mode);
    }

    pub fn set_time_of_day(&mut self, hours: f32) -> f64 {
        fan_out_value!(self, set_time_of_day, hours)
    }

    pub fn set_msaa_samples(&mut self, requested: u32) -> u32 {
        fan_out_value!(self, set_msaa_samples, requested)
    }

    pub fn set_tree_mass(&mut self, layers: u32) -> u32 {
        fan_out_value!(self, set_tree_mass, layers)
    }

    pub fn set_tree_style(&mut self, legacy: bool) {
        fan_out!(self, set_tree_style, legacy);
    }

    pub fn set_conifer_quality(&mut self, quality: crate::vegetation::ConiferQuality) {
        fan_out!(self, set_conifer_quality, quality);
    }

    pub fn tree_mass_max_layers(&self) -> u32 {
        self.primary().tree_mass_max_layers()
    }

    pub fn tree_mass_requested_layers(&self) -> u32 {
        self.primary().tree_mass_requested_layers()
    }

    pub fn conifer_active_layers(&self) -> u32 {
        self.primary().conifer_active_layers()
    }

    pub fn tree_mass_instance_count(&self) -> u32 {
        self.primary().tree_mass_instance_count()
    }

    pub fn legacy_tree_mass_instance_count(&self) -> u32 {
        self.primary().legacy_tree_mass_instance_count()
    }

    pub fn tree_mass_active_instances(&self) -> u32 {
        self.primary().tree_mass_active_instances()
    }

    pub fn conifer_active_trees(&self) -> u32 {
        self.primary().conifer_active_trees()
    }

    pub fn conifer_near_trees(&self) -> u32 {
        self.primary().conifer_near_trees()
    }

    pub fn conifer_far_trees(&self) -> u32 {
        self.primary().conifer_far_trees()
    }

    pub fn conifer_quality(&self) -> crate::vegetation::ConiferQuality {
        self.primary().conifer_quality()
    }
}

impl std::ops::Deref for RendererSet {
    type Target = Renderer;

    /// Read-only access to the primary (flat-first) renderer for the many
    /// getters the viewer exposes. Mutating calls go through the explicit
    /// fan-out methods above so both backends stay in sync.
    fn deref(&self) -> &Self::Target {
        self.primary()
    }
}

impl MeshSink for RendererSet {
    fn set_mesh_visible(&mut self, index: usize, visible: bool) {
        RendererSet::set_mesh_visible(self, index, visible);
    }
    fn set_mesh_model(&mut self, index: usize, model: Mat4) {
        RendererSet::set_mesh_model(self, index, model);
    }
    fn set_mesh_emissive(&mut self, index: usize, emissive: [f32; 3]) {
        RendererSet::set_mesh_emissive(self, index, emissive);
    }
    fn set_mesh_alpha(&mut self, index: usize, alpha: f32) {
        RendererSet::set_mesh_alpha(self, index, alpha);
    }
    #[allow(clippy::too_many_arguments)]
    fn set_shadow_decal(
        &mut self,
        index: usize,
        base: [f32; 3],
        normal: [f32; 3],
        yaw: f32,
        width: f32,
        length: f32,
        light: [f32; 3],
        height: f32,
    ) {
        RendererSet::set_shadow_decal(self, index, base, normal, yaw, width, length, light, height);
    }
    fn sun_direction(&self) -> [f32; 3] {
        self.primary().sun_direction()
    }
}

#[cfg(test)]
mod tests {
    use super::{PresentationSelection, PresentationTarget};

    #[test]
    fn parse_maps_external_names() {
        assert_eq!(
            PresentationTarget::parse("external"),
            PresentationTarget::External
        );
        assert_eq!(
            PresentationTarget::parse("EXTERNAL"),
            PresentationTarget::External
        );
        assert_eq!(
            PresentationTarget::parse("xr"),
            PresentationTarget::External
        );
        assert_eq!(
            PresentationTarget::parse("Xr"),
            PresentationTarget::External
        );
    }

    #[test]
    fn parse_maps_flat_and_unknown_names_to_flat() {
        assert_eq!(PresentationTarget::parse("flat"), PresentationTarget::Flat);
        assert_eq!(PresentationTarget::parse(""), PresentationTarget::Flat);
        assert_eq!(
            PresentationTarget::parse("webgpu"),
            PresentationTarget::Flat
        );
        // Leading/trailing whitespace is not part of the accepted names.
        assert_eq!(
            PresentationTarget::parse(" external "),
            PresentationTarget::Flat
        );
    }

    #[test]
    fn external_select_is_refused_without_external_renderer() {
        let mut selection = PresentationSelection::new(true, false, PresentationTarget::Flat);

        selection.set_active(PresentationTarget::External);

        assert_eq!(selection.active(), PresentationTarget::Flat);
        assert!(selection.renders_flat());
    }

    #[test]
    fn flat_select_is_refused_without_flat_renderer() {
        let mut selection = PresentationSelection::new(false, true, PresentationTarget::External);

        selection.set_active(PresentationTarget::Flat);

        assert_eq!(selection.active(), PresentationTarget::External);
        assert!(!selection.renders_flat());
    }

    #[test]
    fn owned_backends_can_be_selected() {
        let mut duality = PresentationSelection::new(true, true, PresentationTarget::Flat);
        assert_eq!(duality.active(), PresentationTarget::Flat);

        duality.set_active(PresentationTarget::External);
        assert_eq!(duality.active(), PresentationTarget::External);

        duality.set_active(PresentationTarget::Flat);
        assert_eq!(duality.active(), PresentationTarget::Flat);

        let mut flat_only = PresentationSelection::new(true, false, PresentationTarget::Flat);
        flat_only.set_active(PresentationTarget::Flat);
        assert_eq!(flat_only.active(), PresentationTarget::Flat);

        let mut external_only =
            PresentationSelection::new(false, true, PresentationTarget::External);
        external_only.set_active(PresentationTarget::External);
        assert_eq!(external_only.active(), PresentationTarget::External);
    }

    #[test]
    fn render_is_gated_while_external_is_active() {
        let mut selection = PresentationSelection::new(true, true, PresentationTarget::Flat);
        assert!(selection.renders_flat(), "flat draws while flat presents");

        selection.set_active(PresentationTarget::External);
        assert_eq!(selection.active(), PresentationTarget::External);
        assert!(
            !selection.renders_flat(),
            "flat render must be gated while external presents"
        );
    }

    #[test]
    fn external_only_set_never_renders_flat() {
        let selection = PresentationSelection::new(false, true, PresentationTarget::External);
        assert!(selection.has_external());
        assert!(!selection.has_flat());
        assert!(!selection.renders_flat());
    }

    #[test]
    fn selection_reports_owned_backends() {
        let flat = PresentationSelection::new(true, false, PresentationTarget::Flat);
        assert!(flat.has_flat());
        assert!(!flat.has_external());

        let external = PresentationSelection::new(false, true, PresentationTarget::External);
        assert!(!external.has_flat());
        assert!(external.has_external());

        let dual = PresentationSelection::new(true, true, PresentationTarget::Flat);
        assert!(dual.has_flat());
        assert!(dual.has_external());
    }

    #[test]
    fn attaching_external_keeps_flat_active() {
        let mut selection = PresentationSelection::new(true, false, PresentationTarget::Flat);

        assert!(selection.attach_external());

        assert!(selection.has_flat());
        assert!(selection.has_external());
        assert_eq!(selection.active(), PresentationTarget::Flat);
        assert!(selection.renders_flat());
    }

    #[test]
    fn attaching_external_twice_is_a_no_op() {
        let mut selection = PresentationSelection::new(true, false, PresentationTarget::Flat);

        assert!(selection.attach_external());
        assert!(!selection.attach_external());

        assert_eq!(selection.active(), PresentationTarget::Flat);
        assert!(selection.renders_flat());
    }
}
