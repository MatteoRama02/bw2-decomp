//! Corpi che cadono, rimbalzano e rotolano. Valori scelti a occhio, non quelli del gioco.

use crate::solids::Solids;
use glam::{Mat3, Quat, Vec3};

const GRAVITY: f32 = 12.0;
const STEP: f32 = 1.0 / 120.0;
const BOUNCE: f32 = 0.2;
/// Quanto il suolo frena, al secondo, chi scivola e chi rotola.
const DRAG: f32 = 1.5;
const ROLL_DRAG: f32 = 6.0;
const FRICTION: f32 = 0.7;
/// Sotto questa velocità, per questo tempo, un corpo si addormenta.
const STILL: f32 = 0.25;
const SLEEP_AFTER: f32 = 0.5;

/// Il suolo su cui si muovono: quota del terreno e livello dell'acqua.
pub struct Land<'a> {
    pub height: &'a dyn Fn(f32, f32) -> f32,
    pub water: f32,
    pub solids: &'a Solids,
}

impl Land<'_> {
    fn normal(&self, p: Vec3) -> Vec3 {
        const D: f32 = 1.0;
        let h = |x, z| (self.height)(p.x + x, p.z + z);
        Vec3::new(h(-D, 0.0) - h(D, 0.0), 2.0 * D, h(0.0, -D) - h(0.0, D)).normalize()
    }

    /// Primo punto di terra o acqua lungo un raggio.
    pub fn hit(&self, from: Vec3, direction: Vec3) -> Option<Vec3> {
        const REACH: f32 = 4000.0;
        let above = |t: f32| {
            let p = from + direction * t;
            p.y - (self.height)(p.x, p.z).max(self.water)
        };
        let (mut before, mut t) = (0.0, 0.5);
        while above(t) > 0.0 {
            before = t;
            t += (t * 0.02).max(0.5);
            if t > REACH {
                return None;
            }
        }
        for _ in 0..16 {
            let middle = (before + t) / 2.0;
            if above(middle) > 0.0 {
                before = middle;
            } else {
                t = middle;
            }
        }
        Some(from + direction * t)
    }
}

#[derive(Debug, Clone)]
pub struct Body {
    /// Centro.
    pub position: Vec3,
    pub rotation: Quat,
    pub velocity: Vec3,
    pub spin: Vec3,
    /// Metà delle dimensioni.
    pub half: Vec3,
    /// Resta in piedi: persone e animali.
    pub upright: bool,
    pub floats: bool,
    pub asleep: bool,
    pub still: f32,
    /// Ha toccato il suolo dall'ultimo lancio.
    pub landed: bool,
    /// Urto più forte contro il suolo o un edificio dall'ultimo controllo.
    pub shock: f32,
    /// Punto e velocità dell'urto più forte contro un edificio, dall'ultimo controllo.
    pub rammed: Option<(Vec3, f32)>,
}

impl Body {
    pub fn new(position: Vec3, rotation: Quat, half: Vec3) -> Self {
        Self {
            position,
            rotation,
            velocity: Vec3::ZERO,
            spin: Vec3::ZERO,
            half: half.max(Vec3::splat(0.05)),
            upright: false,
            floats: false,
            asleep: true,
            still: 0.0,
            landed: false,
            shock: 0.0,
            rammed: None,
        }
    }

    pub fn throw(&mut self, velocity: Vec3) {
        self.velocity = velocity;
        self.spin = if self.upright {
            Vec3::ZERO
        } else {
            // Rotola nel verso del lancio, tanto più in fretta quanto più è piccolo.
            Vec3::Y.cross(velocity) * 0.3 / self.half.max_element()
        };
        self.asleep = false;
        self.still = 0.0;
        self.landed = false;
        self.shock = 0.0;
    }

    pub fn advance(&mut self, dt: f32, land: &Land) {
        // In un passo nessuno avanza più di mezzo corpo, così non attraversa i muri.
        let slowest = self.half.min_element() * 0.5 / self.velocity.length().max(1.0);
        let steps = (dt / STEP.min(slowest)).ceil().max(1.0);
        for _ in 0..steps as u32 {
            if self.asleep {
                return;
            }
            self.step(dt / steps, land);
        }
    }

    /// Quanto il corpo sporge dal centro in una direzione, come ellissoide.
    pub fn extent(&self, direction: Vec3) -> f32 {
        (self.half * (self.rotation.inverse() * direction)).length()
    }

    /// Pesa in proporzione al volume; il legno è più leggero della pietra.
    pub fn mass(&self) -> f32 {
        let density = if self.floats { 0.15 } else { 1.0 };
        self.half.element_product() * density
    }

    /// Punti che possono toccare terra: gli estremi degli assi e otto spigoli smussati.
    fn points(&self) -> impl Iterator<Item = Vec3> {
        let half = self.half;
        let signs = [-1.0, 1.0];
        let corners = signs.into_iter().flat_map(move |x| {
            signs.into_iter().flat_map(move |y| {
                signs
                    .into_iter()
                    .map(move |z| Vec3::new(x, y, z) * half * 0.65)
            })
        });
        let ends = [Vec3::X, Vec3::Y, Vec3::Z]
            .into_iter()
            .flat_map(move |a| [a * half, -a * half]);
        corners.chain(ends)
    }

    /// Urto contro qualcosa di fermo, in un punto dato rispetto al centro.
    fn bump(&mut self, arm: Vec3, n: Vec3, inverse: &Mat3) {
        let speed = self.velocity + self.spin.cross(arm);
        let into = speed.dot(n);
        if into >= 0.0 {
            return;
        }
        let resist = |axis: Vec3| 1.0 + (*inverse * arm.cross(axis)).cross(arm).dot(axis);
        let bounce = if into < -1.5 { BOUNCE } else { 0.0 };
        let push = -(1.0 + bounce) * into / resist(n);
        let slide = speed - n * into;
        let along = slide.normalize_or_zero();
        let grip = (slide.length() / resist(along)).min(push * FRICTION);
        let impulse = n * push - along * grip;
        self.velocity += impulse;
        self.spin += *inverse * arm.cross(impulse);
    }

    fn step(&mut self, dt: f32, land: &Land) {
        self.velocity.y -= GRAVITY * dt;
        let depth = ((land.water - self.position.y) / self.half.y.min(self.half.x) + 1.0) / 2.0;
        let sunk = depth.clamp(0.0, 1.0);
        if sunk > 0.0 {
            let lift = if self.floats { 1.8 } else { 0.4 };
            self.velocity.y += GRAVITY * lift * sunk * dt;
            self.velocity *= 1.0 - (2.0 * sunk * dt).min(1.0);
            self.spin *= 1.0 - (2.0 * sunk * dt).min(1.0);
        }
        self.position += self.velocity * dt;
        self.rotation = (Quat::from_scaled_axis(self.spin * dt) * self.rotation).normalize();

        // Massa 1: conta solo per l'inerzia, quella di una scatola.
        let squares = self.half * self.half;
        let inertia = Vec3::new(
            squares.y + squares.z,
            squares.x + squares.z,
            squares.x + squares.y,
        ) / 3.0;
        let turn = Mat3::from_quat(self.rotation);
        let inverse = if self.upright {
            Mat3::ZERO
        } else {
            turn * Mat3::from_diagonal(inertia.recip()) * turn.transpose()
        };
        let points: Vec<Vec3> = if self.upright {
            vec![Vec3::NEG_Y * self.half.y]
        } else {
            self.points().map(|p| self.rotation * p).collect()
        };
        let (mut deepest, mut touching) = (0f32, false);
        for arm in points {
            let p = self.position + arm;
            let sunk = (land.height)(p.x, p.z) - p.y;
            if sunk <= 0.0 {
                continue;
            }
            let n = land.normal(p);
            touching = true;
            self.landed = true;
            self.shock = self.shock.max(-self.velocity.dot(n));
            deepest = deepest.max(sunk * n.y);
            self.bump(arm, n, &inverse);
        }
        for c in land.solids.contacts(self) {
            let into = -self.velocity.dot(c.normal);
            self.shock = self.shock.max(into);
            if into > self.rammed.map_or(0.0, |r| r.1) {
                self.rammed = Some((c.point, into));
            }
            self.bump(c.point - self.position, c.normal, &inverse);
            self.position += c.normal * c.depth * 0.5;
            touching |= c.normal.y > 0.4;
        }
        if touching {
            self.position.y += deepest * 0.3;
            self.velocity *= 1.0 - (DRAG * dt).min(1.0);
            self.spin *= 1.0 - (ROLL_DRAG * dt).min(1.0);
        }
        let speed = self.velocity.length() + self.spin.length() * self.half.max_element();
        let rests = touching || (self.floats && sunk > 0.0);
        self.still = if rests && speed < STILL {
            self.still + dt
        } else {
            0.0
        };
        self.asleep = self.still > SLEEP_AFTER;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn land<'a>(height: &'a dyn Fn(f32, f32) -> f32, water: f32, solids: &'a Solids) -> Land<'a> {
        Land {
            height,
            water,
            solids,
        }
    }

    fn flat(solids: &Solids) -> Land<'_> {
        land(&|_, _| 0.0, -100.0, solids)
    }

    fn settle(body: &mut Body, land: &Land, seconds: f32) {
        for _ in 0..(seconds * 60.0) as u32 {
            body.advance(1.0 / 60.0, land);
            assert!(body.position.is_finite() && body.rotation.is_finite());
        }
    }

    #[test]
    fn a_thrown_rock_lands_ahead_and_stops() {
        let mut b = Body::new(Vec3::new(0.0, 3.0, 0.0), Quat::IDENTITY, Vec3::ONE);
        b.throw(Vec3::new(15.0, 8.0, 0.0));
        settle(&mut b, &flat(&Solids::default()), 20.0);
        assert!(b.asleep, "{b:?}");
        assert!(b.landed && b.shock > 5.0 && b.rammed.is_none(), "{b:?}");
        assert!(
            (15.0..45.0).contains(&b.position.x) && b.position.z.abs() < 8.0,
            "{b:?}"
        );
        assert!((0.5..1.2).contains(&b.position.y), "{b:?}");
    }

    #[test]
    fn a_thrown_tree_ends_up_lying_down() {
        let half = Vec3::new(1.0, 5.0, 1.0);
        let mut b = Body::new(Vec3::new(0.0, 8.0, 0.0), Quat::IDENTITY, half);
        b.throw(Vec3::new(12.0, 5.0, 3.0));
        settle(&mut b, &flat(&Solids::default()), 30.0);
        assert!((b.rotation * Vec3::Y).y.abs() < 0.4, "{b:?}");
        assert!(b.position.y < 2.0 && b.asleep, "{b:?}");
    }

    #[test]
    fn people_stay_upright_and_wood_floats() {
        let half = Vec3::new(0.3, 0.9, 0.3);
        let mut b = Body::new(Vec3::Y * 10.0, Quat::IDENTITY, half);
        b.upright = true;
        b.throw(Vec3::new(5.0, 0.0, 0.0));
        settle(&mut b, &flat(&Solids::default()), 10.0);
        assert_eq!(b.rotation, Quat::IDENTITY);
        assert!(b.asleep && (b.position.y - 0.9).abs() < 0.1, "{b:?}");

        let none = Solids::default();
        let sea = land(&|_, _| -50.0, 0.0, &none);
        let height = |floats| {
            let mut b = Body::new(Vec3::Y * 5.0, Quat::IDENTITY, Vec3::ONE);
            b.floats = floats;
            b.throw(Vec3::ZERO);
            settle(&mut b, &sea, 40.0);
            b.position.y
        };
        assert!(height(true).abs() < 1.5);
        assert!(height(false) < -45.0);
    }

    #[test]
    fn walls_stop_even_fast_small_things() {
        let wall = Solids::wall(20.0);
        for (size, speed) in [(1.0, 15.0), (0.2, 50.0), (3.0, 40.0)] {
            let start = Vec3::new(0.0, 4.0, 0.0);
            let mut b = Body::new(start, Quat::IDENTITY, Vec3::splat(size));
            b.throw(Vec3::new(speed, 2.0, 0.0));
            settle(&mut b, &flat(&wall), 15.0);
            assert!(b.position.x < 20.0 && b.asleep, "{size} {speed} {b:?}");
        }
    }

    #[test]
    fn a_ray_finds_ground_or_water() {
        let none = Solids::default();
        let hill = land(&|x, _| x - 20.0, 0.0, &none);
        let down = |x| hill.hit(Vec3::new(x, 100.0, 0.0), Vec3::NEG_Y).unwrap();
        assert!((down(50.0).y - 30.0).abs() < 0.1);
        assert!(down(5.0).y.abs() < 0.1);
        assert!(hill.hit(Vec3::Y * 10.0, Vec3::Y).is_none());
    }
}
