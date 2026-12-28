//! Edifici, mura e arredi contro cui si va a sbattere, triangolo per triangolo.

use crate::{
    body::Body,
    scene::{Batch, Detail, Surface},
};
use glam::{Quat, Vec3};
use std::collections::HashMap;

/// Lato delle celle in cui è divisa l'isola.
const CELL: f32 = 32.0;

struct Shape {
    triangles: Vec<[Vec3; 3]>,
    radius: f32,
}

struct Solid {
    shape: usize,
    position: Vec3,
    rotation: Quat,
    scale: f32,
}

pub struct Contact {
    pub point: Vec3,
    /// Dalla superficie verso il corpo.
    pub normal: Vec3,
    pub depth: f32,
}

#[derive(Default)]
pub struct Solids {
    shapes: Vec<Shape>,
    solids: Vec<Solid>,
    cells: HashMap<(i32, i32), Vec<usize>>,
}

/// Rotazione attorno alla verticale, dal coseno e dal seno usati per il disegno.
pub fn turned(cos: f32, sin: f32) -> Quat {
    Quat::from_rotation_y(-sin.atan2(cos))
}

/// Punto di un triangolo più vicino a `p`.
fn closest([a, b, c]: [Vec3; 3], p: Vec3) -> Vec3 {
    let n = (b - a).cross(c - a);
    let inside = |from: Vec3, to: Vec3| (to - from).cross(p - from).dot(n) >= 0.0;
    if inside(a, b) && inside(b, c) && inside(c, a) && n.length_squared() > 0.0 {
        return p - n * (p - a).dot(n) / n.length_squared();
    }
    let edge = |from: Vec3, to: Vec3| {
        let along = to - from;
        let t = (p - from).dot(along) / along.length_squared().max(1e-12);
        from + along * t.clamp(0.0, 1.0)
    };
    let far = |q: &Vec3| q.distance_squared(p);
    let (x, y, z) = (edge(a, b), edge(b, c), edge(c, a));
    let first = if far(&x) < far(&y) { x } else { y };
    if far(&first) < far(&z) {
        first
    } else {
        z
    }
}

fn cells(centre: Vec3, radius: f32) -> impl Iterator<Item = (i32, i32)> {
    let cell = |v: f32| (v / CELL).floor() as i32;
    let (x0, x1) = (cell(centre.x - radius), cell(centre.x + radius));
    let (z0, z1) = (cell(centre.z - radius), cell(centre.z + radius));
    (x0..=x1).flat_map(move |x| (z0..=z1).map(move |z| (x, z)))
}

impl Solids {
    /// `loose` dice quali modelli si possono spostare: di quelli si occupa la mano.
    pub fn new(batches: &[Batch], loose: impl Fn(&str) -> bool) -> Self {
        let mut all = Self::default();
        for b in batches {
            let soft = b.model.starts_with("m_crop") || b.model.starts_with("m_foliage");
            if soft || loose(&b.model) {
                continue;
            }
            let point = |i: u16| Vec3::from(b.vertices[usize::from(i)].position);
            let hard =
                |p: &&crate::scene::Part| p.surface != Surface::Blend && p.range != Detail::Far;
            let triangles: Vec<[Vec3; 3]> = b
                .parts
                .iter()
                .filter(hard)
                .flat_map(|p| {
                    b.indices[p.indices.start as usize..p.indices.end as usize]
                        .as_chunks::<3>()
                        .0
                })
                .map(|t| t.map(point))
                .collect();
            all.add(triangles, &b.instances);
        }
        all
    }

    fn add(&mut self, triangles: Vec<[Vec3; 3]>, instances: &[[f32; 6]]) {
        let points = triangles.iter().flatten();
        let radius = points.map(|p| p.length()).fold(0.0, f32::max);
        let shape = self.shapes.len();
        self.shapes.push(Shape { triangles, radius });
        for &[x, y, z, scale, cos, sin] in instances {
            let position = Vec3::new(x, y, z);
            for cell in cells(position, radius * scale) {
                self.cells.entry(cell).or_default().push(self.solids.len());
            }
            self.solids.push(Solid {
                shape,
                position,
                rotation: turned(cos, sin),
                scale,
            });
        }
    }

    /// Il punto in cui un corpo è più immerso in ciascun oggetto vicino.
    pub fn contacts(&self, body: &Body) -> Vec<Contact> {
        let reach = body.half.max_element();
        let near = cells(body.position, reach).filter_map(|c| self.cells.get(&c));
        let mut near: Vec<usize> = near.flatten().copied().collect();
        near.sort_unstable();
        near.dedup();
        let deepest = |i: usize| {
            let solid = &self.solids[i];
            let shape = &self.shapes[solid.shape];
            let away = body.position - solid.position;
            if away.length() > shape.radius * solid.scale + reach {
                return None;
            }
            let centre = solid.rotation.inverse() * away / solid.scale;
            let r = Vec3::splat(reach / solid.scale);
            let (low, high) = (centre - r, centre + r);
            let mut best: Option<Contact> = None;
            for &t in &shape.triangles {
                let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
                if lo.cmpgt(high).any() || hi.cmplt(low).any() {
                    continue;
                }
                let point = solid.rotation * closest(t, centre) * solid.scale + solid.position;
                let gap = body.position - point;
                let normal = gap.normalize_or(Vec3::Y);
                let depth = body.extent(normal) - gap.length();
                if depth > best.as_ref().map_or(0.0, |b| b.depth) {
                    best = Some(Contact {
                        point,
                        normal,
                        depth,
                    });
                }
            }
            best
        };
        near.into_iter().filter_map(deepest).collect()
    }

    /// Un muro lungo l'asse z, per le prove.
    #[cfg(test)]
    pub fn wall(x: f32) -> Self {
        let corner = |y, z| Vec3::new(0.0, y, z);
        let (a, b, c, d) = (
            corner(0.0, -50.0),
            corner(20.0, -50.0),
            corner(20.0, 50.0),
            corner(0.0, 50.0),
        );
        let mut all = Self::default();
        all.add(vec![[a, b, c], [a, c, d]], &[[x, 0.0, 0.0, 1.0, 1.0, 0.0]]);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closest_points_of_a_triangle() {
        let t = [Vec3::ZERO, Vec3::X * 4.0, Vec3::Z * 4.0];
        assert!(closest(t, Vec3::new(1.0, 3.0, 1.0)).distance(Vec3::new(1.0, 0.0, 1.0)) < 1e-5);
        assert!(closest(t, Vec3::new(2.0, 1.0, -5.0)).distance(Vec3::X * 2.0) < 1e-5);
        assert!(closest(t, Vec3::new(9.0, 0.0, 0.0)).distance(Vec3::X * 4.0) < 1e-5);
    }

    #[test]
    fn a_wall_is_touched_only_nearby() {
        let wall = Solids::wall(10.0);
        let at = |x| Body::new(Vec3::new(x, 5.0, 30.0), Quat::IDENTITY, Vec3::ONE);
        assert!(wall.contacts(&at(8.0)).is_empty());
        let hit = wall.contacts(&at(9.4));
        assert_eq!(hit.len(), 1);
        assert!((hit[0].depth - 0.4).abs() < 1e-4);
        assert!(hit[0].normal.distance(Vec3::NEG_X) < 1e-4);
    }
}
