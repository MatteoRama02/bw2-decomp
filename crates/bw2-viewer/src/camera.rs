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
    /// Telecamera iniziale della mappa: posizione e punto osservato.
    pub fn from_map([x, y, z, tx, ty, tz]: [f32; 6]) -> Self {
        let d = Vec3::new(tx - x, ty - y, tz - z).normalize_or(Vec3::NEG_Z);
        Self {
            eye: Vec3::new(x, y, z),
            yaw: d.x.atan2(-d.z),
            pitch: d.y.asin(),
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
        Mat4::perspective_infinite_reverse_rh(0.9, aspect, 0.5)
            * Mat4::look_to_rh(self.eye, self.forward(), Vec3::Y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_camera_looks_at_its_target() {
        let c = Camera::from_map([1.0, 2.0, 3.0, 4.0, 1.0, 9.0]);
        assert!(c.forward().distance(Vec3::new(3.0, -1.0, 6.0).normalize()) < 1e-5);
    }
}
