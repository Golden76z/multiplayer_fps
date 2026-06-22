//! First-person camera. Yaw rotates about +Y (0 looks toward +X); pitch tilts up.

use glam::{Mat4, Vec3};

#[derive(Clone, Copy)]
pub struct Camera {
    pub pos: Vec3,
    pub yaw: f32,   // radians
    pub pitch: f32, // radians
    pub fov_deg: f32,
    pub znear: f32,
    pub zfar: f32,
}

impl Camera {
    pub fn new(pos: Vec3, yaw: f32) -> Camera {
        Camera {
            pos,
            yaw,
            pitch: 0.0,
            fov_deg: shared::config::FOV_DEG,
            znear: shared::config::Z_NEAR,
            zfar: shared::config::Z_FAR,
        }
    }

    /// Unit view direction from yaw/pitch.
    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(cy * cp, sp, sy * cp)
    }

    /// Horizontal (XZ) forward, used for movement.
    pub fn forward_flat(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        Vec3::new(cy, 0.0, sy)
    }

    /// Horizontal right vector (forward_flat rotated +90° about Y).
    pub fn right_flat(&self) -> Vec3 {
        let f = self.forward_flat();
        Vec3::new(-f.z, 0.0, f.x)
    }

    /// Combined view-projection matrix for the given aspect ratio (wgpu clip space).
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let view = Mat4::look_to_rh(self.pos, self.forward(), Vec3::Y);
        let proj = Mat4::perspective_rh(self.fov_deg.to_radians(), aspect.max(0.01), self.znear, self.zfar);
        proj * view
    }
}
