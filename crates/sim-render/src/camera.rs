use glam::{Mat4, Vec3};

/// Default near plane shared by garage/track/other renderers.
pub const DEFAULT_DEPTH_NEAR: f32 = 0.1;
/// Default far plane shared by garage/track/other renderers.
pub const DEFAULT_DEPTH_FAR: f32 = 5000.0;

/// Sanitize a near/far depth range, falling back to the default 0.1/5000 pair.
pub fn sanitize_depth_range(near: f32, far: f32) -> (f32, f32) {
    let near = if near.is_finite() && near > 0.0 {
        near
    } else {
        DEFAULT_DEPTH_NEAR
    };
    let far = if far.is_finite() && far > near {
        far
    } else {
        DEFAULT_DEPTH_FAR.max(near + 1.0)
    };
    (near, far)
}

#[derive(Debug, Clone, Copy)]
pub struct Camera {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub fov_y: f32,
}

impl Camera {
    #[allow(dead_code)]
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.view_proj_with_near(aspect, DEFAULT_DEPTH_NEAR, DEFAULT_DEPTH_FAR)
    }

    pub fn view_proj_with_near(&self, aspect: f32, near: f32, far: f32) -> Mat4 {
        let eye = Vec3::from_array(self.eye);
        let target = Vec3::from_array(self.target);
        let view = Mat4::look_at_rh(eye, target, Vec3::Y);
        let (near, far) = sanitize_depth_range(near, far);
        let projection = Mat4::perspective_rh(self.fov_y, aspect.max(0.01), near, far);
        projection * view
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec4;

    fn test_camera() -> Camera {
        Camera {
            eye: [0.0, 0.0, 0.0],
            target: [0.0, 0.0, -1.0],
            fov_y: 1.0,
        }
    }

    fn depth_ndc(view_proj: Mat4, distance: f32) -> f32 {
        let clip = view_proj * Vec4::new(0.0, 0.0, -distance, 1.0);
        clip.z / clip.w
    }

    #[test]
    fn default_view_proj_matches_explicit_default_depth_range() {
        let camera = test_camera();
        let default = camera.view_proj(16.0 / 9.0);
        let explicit =
            camera.view_proj_with_near(16.0 / 9.0, DEFAULT_DEPTH_NEAR, DEFAULT_DEPTH_FAR);
        assert_eq!(default, explicit);

        let near_point = depth_ndc(default, DEFAULT_DEPTH_NEAR);
        let far_point = depth_ndc(default, DEFAULT_DEPTH_FAR);
        assert!(near_point.abs() < 1e-4, "near ndc {near_point}");
        assert!((far_point - 1.0).abs() < 1e-4, "far ndc {far_point}");
    }

    #[test]
    fn mode_specific_near_plane_improves_isometric_depth_resolution() {
        let camera = test_camera();
        let aspect = 16.0 / 9.0;
        let old = camera.view_proj_with_near(aspect, 0.1, 5000.0);
        let isometric = camera.view_proj_with_near(aspect, 2.0, 5000.0);

        let old_at_31m = depth_ndc(old, 31.0);
        let isometric_at_31m = depth_ndc(isometric, 31.0);
        assert!(
            isometric_at_31m < old_at_31m,
            "near=2 must map 31 m earlier in the depth range: {isometric_at_31m} vs {old_at_31m}"
        );

        // A point 1 m ahead is clipped by near=2 but visible with the default.
        assert!(depth_ndc(old, 1.0) > 0.0 && depth_ndc(old, 1.0) < 1.0);
        assert!(depth_ndc(isometric, 1.0) < 0.0);
        let far_at_near = depth_ndc(isometric, 2.0);
        let far_at_far = depth_ndc(isometric, 5000.0);
        assert!(far_at_near.abs() < 1e-4, "near clip {far_at_near}");
        assert!((far_at_far - 1.0).abs() < 1e-4, "far clip {far_at_far}");
    }

    #[test]
    fn invalid_depth_ranges_fall_back_safely() {
        assert_eq!(
            sanitize_depth_range(0.0, 5000.0),
            (DEFAULT_DEPTH_NEAR, DEFAULT_DEPTH_FAR)
        );
        assert_eq!(
            sanitize_depth_range(f32::NAN, 5000.0),
            (DEFAULT_DEPTH_NEAR, DEFAULT_DEPTH_FAR)
        );
        let (near, far) = sanitize_depth_range(2.0, 1.0);
        assert_eq!(near, 2.0);
        assert!(far > near);
        let camera = test_camera();
        let _ = camera.view_proj_with_near(1.0, -1.0, f32::INFINITY);
    }
}
