use glam::{Mat4, Vec3};

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub eye: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    /// Campo visivo verticale, in radianti.
    pub fov: f32,
}

/// Campo visivo verticale, come nel gioco.
const FOV: f32 = bw2_world::DEFAULT_LENS * std::f32::consts::PI / 180.0;

impl Camera {
    pub fn overview(size: Vec3) -> Self {
        Self {
            eye: Vec3::new(size.x * 0.5, size.x * 0.42, size.z * 1.12),
            yaw: 0.0,
            pitch: -0.62,
            roll: 0.0,
            fov: FOV,
        }
    }
    /// Telecamera iniziale della mappa: posizione e punto osservato.
    pub fn from_map([x, y, z, tx, ty, tz]: [f32; 6]) -> Self {
        let d = Vec3::new(tx - x, ty - y, tz - z).normalize_or(Vec3::NEG_Z);
        Self {
            eye: Vec3::new(x, y, z),
            yaw: d.x.atan2(-d.z),
            pitch: d.y.asin(),
            roll: 0.0,
            fov: FOV,
        }
    }
    /// Telecamera di una scena.
    pub fn from_view(v: bw2_world::View) -> Self {
        let ([x, y, z], [tx, ty, tz]) = (v.eye, v.focus);
        Self {
            roll: v.roll.to_radians(),
            fov: v.lens.clamp(1.0, 170.0).to_radians(),
            ..Self::from_map([x, y, z, tx, ty, tz])
        }
    }
    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(sy * cp, sp, -cy * cp)
    }
    /// Il gioco usa assi sinistrorsi: guardando verso z, x sta a destra.
    pub fn right(&self) -> Vec3 {
        Vec3::Y.cross(self.forward()).normalize()
    }
    pub fn up(&self) -> Vec3 {
        self.forward().cross(self.right())
    }
    /// Direzione del raggio che passa per un punto dello schermo, da -1 a 1 con y verso l'alto.
    pub fn ray(&self, [x, y]: [f32; 2], aspect: f32) -> Vec3 {
        let (right, up) = (self.right(), self.up());
        let half = (self.fov / 2.0).tan();
        (self.forward() + right * x * half * aspect + up * y * half).normalize()
    }
    pub fn turn(&mut self, dx: f32, dy: f32) {
        self.yaw += dx;
        self.pitch = (self.pitch + dy).clamp(-1.5, 1.5);
    }
    pub fn matrix(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_infinite_reverse_rh(self.fov, aspect, 0.5)
            * Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))
            * Mat4::from_rotation_z(self.roll)
            * Mat4::look_to_rh(self.eye, self.forward(), Vec3::Y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rays_go_through_their_screen_point() {
        let c = Camera::from_map([1.0, 9.0, 3.0, 4.0, 1.0, 9.0]);
        let p = c.eye + c.ray([0.5, -0.3], 1.6) * 20.0;
        let clip = c.matrix(1.6).project_point3(p);
        assert!((clip.x - 0.5).abs() < 1e-4 && (clip.y + 0.3).abs() < 1e-4);
    }

    #[test]
    fn x_is_on_the_right_when_looking_along_z() {
        let c = Camera::from_map([0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
        assert!(c.right().distance(Vec3::X) < 1e-5 && c.up().distance(Vec3::Y) < 1e-5);
        let on_screen = c.matrix(1.0).project_point3(Vec3::new(1.0, 2.0, 5.0));
        assert!(on_screen.x > 0.0 && on_screen.y > 0.0);
    }

    #[test]
    fn map_camera_looks_at_its_target() {
        let c = Camera::from_map([1.0, 2.0, 3.0, 4.0, 1.0, 9.0]);
        assert!(c.forward().distance(Vec3::new(3.0, -1.0, 6.0).normalize()) < 1e-5);
    }
}
