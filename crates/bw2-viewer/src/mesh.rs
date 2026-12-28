use bw2_formats::terrain::Terrain;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

/// Quad per lato di un blocco: abbastanza piccolo per scartare ciò che è fuori vista.
const CHUNK: usize = 64;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [i8; 4],
    pub colour: [u8; 4],
}

pub struct Chunk {
    pub indices: std::ops::Range<u32>,
    pub min: Vec3,
    pub max: Vec3,
}

pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub chunks: Vec<Chunk>,
    pub size: Vec3,
    pub water: f32,
}

impl Mesh {
    pub fn new(t: &Terrain) -> Self {
        let mut vertices = Vec::with_capacity(t.width * t.height);
        for y in 0..t.height {
            for x in 0..t.width {
                let (l, r) = (x.saturating_sub(1), (x + 1).min(t.width - 1));
                let (u, d) = (y.saturating_sub(1), (y + 1).min(t.height - 1));
                let dx = (t.elevation(r, y) - t.elevation(l, y)) / ((r - l) as f32 * t.cell_size);
                let dz = (t.elevation(x, d) - t.elevation(x, u)) / ((d - u) as f32 * t.cell_size);
                let n = Vec3::new(-dx, 1.0, -dz).normalize() * 127.0;
                let [red, green, blue] = t.colour(x, y);
                vertices.push(Vertex {
                    position: [
                        x as f32 * t.cell_size,
                        t.elevation(x, y),
                        y as f32 * t.cell_size,
                    ],
                    normal: [n.x as i8, n.y as i8, n.z as i8, 0],
                    colour: [red, green, blue, 255],
                });
            }
        }
        let (mut indices, mut chunks) = (Vec::new(), Vec::new());
        for cy in (0..t.height - 1).step_by(CHUNK) {
            for cx in (0..t.width - 1).step_by(CHUNK) {
                let start = indices.len() as u32;
                let (ex, ey) = (
                    (cx + CHUNK).min(t.width - 1),
                    (cy + CHUNK).min(t.height - 1),
                );
                for y in cy..ey {
                    for x in cx..ex {
                        let a = (y * t.width + x) as u32;
                        let c = a + t.width as u32;
                        indices.extend([a, c, a + 1, a + 1, c, c + 1]);
                    }
                }
                let (mut min, mut max) = (Vec3::MAX, Vec3::MIN);
                for y in cy..=ey {
                    for v in &vertices[y * t.width + cx..=y * t.width + ex] {
                        min = min.min(v.position.into());
                        max = max.max(v.position.into());
                    }
                }
                chunks.push(Chunk {
                    indices: start..indices.len() as u32,
                    min,
                    max,
                });
            }
        }
        let size = Vec3::new(t.width as f32, 0.0, t.height as f32) * t.cell_size;
        Self {
            vertices,
            indices,
            chunks,
            size,
            water: t.sea_level,
        }
    }
}

impl Chunk {
    pub fn visible(&self, m: &Mat4) -> bool {
        visible(self.min, self.max, m)
    }
}

/// Falso solo se la scatola è interamente oltre un piano della vista (z invertita).
pub fn visible(min: Vec3, max: Vec3, m: &Mat4) -> bool {
    let mut outside = [true; 5];
    for i in 0..8 {
        let pick = |bit: usize, a: f32, b: f32| if i & bit == 0 { a } else { b };
        let p = Vec3::new(
            pick(1, min.x, max.x),
            pick(2, min.y, max.y),
            pick(4, min.z, max.z),
        );
        let c = *m * p.extend(1.0);
        let tests = [c.x < -c.w, c.x > c.w, c.y < -c.w, c.y > c.w, c.z > c.w];
        outside.iter_mut().zip(tests).for_each(|(o, t)| *o &= t);
    }
    !outside.contains(&true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Camera;

    #[test]
    fn culling_keeps_front_and_drops_back() {
        let cam = Camera {
            eye: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
        };
        let m = cam.matrix(1.5);
        let at = |c: Vec3| Chunk {
            indices: 0..0,
            min: c - 5.0,
            max: c + 5.0,
        };
        assert!(at(cam.forward() * 100.0).visible(&m));
        assert!(at(Vec3::ZERO).visible(&m));
        assert!(!at(cam.forward() * -100.0).visible(&m));
    }
}
