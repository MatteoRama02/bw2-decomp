use glam::{Mat4, Vec3};

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub eye: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

impl Camera {
    pub fn overview(size: Vec3) -> Self {
        Self {
            eye: Vec3::new(size.x * 0.5, size.x * 0.42, size.z * 1.12),
            yaw: 0.0,
            pitch: -0.62,
        }
    }
    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(sy * cp, sp, -cy * cp)
    }
    pub fn right(&self) -> Vec3 {
        self.forward().cross(Vec3::Y).normalize()
    }
    pub fn turn(&mut self, dx: f32, dy: f32) {
        self.yaw += dx;
        self.pitch = (self.pitch + dy).clamp(-1.5, 1.5);
    }
    pub fn matrix(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_infinite_reverse_rh(0.9, aspect, 1.0)
            * Mat4::look_to_rh(self.eye, self.forward(), Vec3::Y)
    }
}
