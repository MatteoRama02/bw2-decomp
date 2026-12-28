//! La telecamera mossa dalla mano: si trascina il terreno, si gira attorno a un punto e ci si
//! avvicina con la rotellina.

use crate::{body::Land, camera::Camera};
use bw2_world::{Freedom, Motion, World, MOVE, TURN};
use glam::{Quat, Vec3};

/// Radianti per punto di spostamento del mouse.
const SPEED: f32 = 0.005;
/// Quanto resta della distanza a ogni scatto della rotellina.
const NOTCH: f32 = 0.88;
const NEAREST: f32 = 6.0;
const FARTHEST: f32 = 1500.0;
/// Limiti dell'inclinazione, in radianti: quasi a piombo, e appena sopra l'orizzonte.
const TILT: (f32, f32) = (-1.5, 0.25);
/// Altezza minima dal suolo.
const CLEAR: f32 = 1.5;
/// Distanza a cui porta un doppio clic.
const CLOSE: f32 = 40.0;
/// Quanto può spostarsi la telecamera a ogni fotogramma, rispetto alla sua altezza.
const STRIDE: f32 = 2.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Grip {
    /// La mano tiene il terreno.
    Land,
    /// La telecamera gira attorno alla mano.
    Pivot,
}

pub const FREE: Freedom = Freedom {
    sideways: true,
    forward: true,
    turn: true,
    tilt: true,
    zoom: true,
};

#[derive(Default)]
pub struct Steer {
    hold: Option<(Grip, Vec3)>,
    /// Scatti della rotellina non ancora percorsi.
    zoom: f32,
    /// Punto a cui ci si sta avvicinando da soli.
    goal: Option<Vec3>,
}

impl Steer {
    pub fn hold(&mut self, grip: Grip, at: Option<Vec3>) {
        self.goal = None;
        self.hold = at.map(|at| (grip, at));
    }

    pub fn release(&mut self) {
        self.hold = None;
    }

    pub fn turning(&self) -> bool {
        matches!(self.hold, Some((Grip::Pivot, _)))
    }

    pub fn busy(&self) -> bool {
        self.zoom != 0.0 || self.goal.is_some()
    }

    /// Vola verso un punto e si ferma a guardarlo da vicino.
    pub fn approach(&mut self, at: Vec3) {
        self.goal = Some(at);
    }

    /// Punto a cui la mano resta attaccata.
    pub fn anchor(&self) -> Option<Vec3> {
        self.hold.filter(|h| h.0 == Grip::Pivot).map(|h| h.1)
    }

    pub fn action(&self) -> Option<u32> {
        self.hold.map(|(grip, _)| match grip {
            Grip::Land => MOVE,
            Grip::Pivot => TURN,
        })
    }

    pub fn scroll(&mut self, notches: f32) {
        self.goal = None;
        self.zoom += notches;
    }

    /// Gira attorno al punto tenuto. `dx` e `dy` vanno verso destra e verso il basso.
    pub fn drag(
        &self,
        camera: &mut Camera,
        (dx, dy): (f32, f32),
        land: &Land,
        world: Option<&mut World>,
    ) {
        let Some((Grip::Pivot, pivot)) = self.hold else {
            return;
        };
        let free = world.as_ref().map_or(FREE, |w| w.steering.freedom());
        let turn = if free.turn { -dx * SPEED } else { 0.0 };
        let mut rise = if free.tilt { dy * SPEED } else { 0.0 };
        rise = camera.pitch - (camera.pitch - rise).clamp(TILT.0, TILT.1);
        let before = *camera;
        // Prima si inclina attorno all'asse laterale, poi si gira attorno alla verticale.
        let tilted = Quat::from_axis_angle(camera.right(), rise) * (camera.eye - pivot);
        camera.eye = pivot + Quat::from_rotation_y(-turn) * tilted;
        camera.pitch -= rise;
        camera.yaw += turn;
        // Contro una collina ci si ferma.
        if camera.eye.y < floor(camera.eye, land) {
            *camera = before;
            return;
        }
        if let Some(w) = world {
            w.steered(Motion::Turn(turn));
            w.steered(Motion::Tilt(rise));
        }
    }

    /// Porta il punto tenuto sotto il puntatore e percorre gli scatti della rotellina.
    /// `ray` è la direzione del puntatore.
    pub fn advance(
        &mut self,
        dt: f32,
        camera: &mut Camera,
        ray: Option<Vec3>,
        land: &Land,
        world: Option<&mut World>,
    ) {
        let free = world.as_ref().map_or(FREE, |w| w.steering.freedom());
        if let (Some((Grip::Land, held)), Some(ray)) = (self.hold, ray) {
            // Verso l'orizzonte il piano è troppo lontano per seguirlo.
            let t = (held.y - camera.eye.y) / ray.y;
            if ray.y < -0.03 && t > 0.0 {
                let mut step = held - (camera.eye + ray * t);
                let right = camera.right();
                let ahead = right.cross(Vec3::Y);
                let (side, along) = (step.dot(right), step.dot(ahead));
                step = Vec3::ZERO;
                if free.sideways {
                    step += right * side;
                }
                if free.forward {
                    step += ahead * along;
                }
                let most = (camera.eye.y - held.y).max(5.0) * STRIDE;
                camera.eye += step.clamp_length_max(most);
            }
        }
        if !free.zoom {
            self.zoom = 0.0;
            self.goal = None;
        }
        if let Some(goal) = self.goal {
            // Lo sguardo non cambia: ci si ferma con il punto al centro dello schermo.
            let left = goal - camera.forward() * CLOSE - camera.eye;
            camera.eye += left * (1.0 - (-4.0 * dt).exp());
            if left.length() < 0.5 {
                self.goal = None;
            }
        }
        if self.zoom != 0.0 {
            let part = self.zoom * (1.0 - (-10.0 * dt).exp());
            let part = if self.zoom.abs() < 0.02 {
                self.zoom
            } else {
                part
            };
            self.zoom -= part;
            let direction = ray.unwrap_or(camera.forward());
            let target = land.hit(camera.eye, direction);
            // Verso il cielo ci si muove come se ci fosse qualcosa a mezza distanza.
            let target = target.unwrap_or(camera.eye + direction * 100.0);
            let away = camera.eye - target;
            let near = away.length();
            let to = (near * NOTCH.powf(part)).clamp(NEAREST.min(near), FARTHEST.max(near));
            camera.eye = target + away.normalize_or(Vec3::Y) * to;
            if let Some(w) = world {
                w.steered(Motion::Zoom(part));
            }
        }
        camera.eye.y = camera.eye.y.max(floor(camera.eye, land));
    }
}

fn floor(at: Vec3, land: &Land) -> f32 {
    (land.height)(at.x, at.z).max(land.water) + CLEAR
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solids::Solids;

    fn with_land(test: impl FnOnce(&Land)) {
        test(&Land {
            height: &|_, _| 0.0,
            water: -10.0,
            solids: &Solids::new(&[], |_| false),
        });
    }
    fn camera() -> Camera {
        Camera::from_map([0.0, 20.0, 0.0, 0.0, 0.0, 20.0])
    }

    #[test]
    fn the_held_ground_follows_the_pointer() {
        with_land(|land| {
            let (mut c, mut s) = (camera(), Steer::default());
            let held = land.hit(c.eye, c.ray([0.0, 0.0], 1.5));
            s.hold(Grip::Land, held);
            for _ in 0..3 {
                let ray = c.ray([-0.5, 0.2], 1.5);
                s.advance(0.02, &mut c, Some(ray), land, None);
            }
            let at = c.matrix(1.5).project_point3(held.unwrap());
            assert!(
                (at.x + 0.5).abs() < 1e-2 && (at.y - 0.2).abs() < 1e-2,
                "{at}"
            );
            // Trascinando a sinistra ci si sposta a destra, senza cambiare quota.
            assert!(c.eye.x > 1.0 && (c.eye.y - 20.0).abs() < 1e-3);
        });
    }

    #[test]
    fn turning_keeps_the_point_still_on_the_screen() {
        with_land(|land| {
            let (mut c, mut s) = (camera(), Steer::default());
            let pivot = Vec3::new(3.0, 0.0, 18.0);
            let before = c.matrix(1.5).project_point3(pivot);
            s.hold(Grip::Pivot, Some(pivot));
            s.drag(&mut c, (-120.0, 40.0), land, None);
            let after = c.matrix(1.5).project_point3(pivot);
            assert!(before.distance(after) < 1e-3, "{before} {after}");
            // A sinistra si gira verso destra, all'indietro si sale.
            assert!(c.eye.x > 5.0 && c.eye.y > 21.0, "{}", c.eye);
        });
    }

    #[test]
    fn the_wheel_moves_along_the_pointer_and_stops_near_the_ground() {
        with_land(|land| {
            let (mut c, mut s) = (camera(), Steer::default());
            let (far, ray) = (c.eye.length(), c.forward());
            s.scroll(3.0);
            (0..200).for_each(|_| s.advance(0.02, &mut c, Some(ray), land, None));
            let target = Vec3::new(0.0, 0.0, 20.0);
            let expected = Vec3::new(0.0, 20.0, -20.0).length() * NOTCH.powi(3);
            assert!((c.eye.distance(target) - expected).abs() < 0.1, "{far}");
            assert!(!s.busy());
            s.scroll(99.0);
            (0..400).for_each(|_| s.advance(0.02, &mut c, Some(ray), land, None));
            assert!((c.eye.distance(target) - NEAREST).abs() < 0.1);
        });
    }

    #[test]
    fn a_double_click_flies_there_without_turning() {
        with_land(|land| {
            let (mut c, mut s) = (camera(), Steer::default());
            let before = c;
            let goal = Vec3::new(60.0, 0.0, 90.0);
            s.approach(goal);
            (0..400).for_each(|_| s.advance(0.02, &mut c, None, land, None));
            assert!(!s.busy() && (c.yaw, c.pitch) == (before.yaw, before.pitch));
            assert!((c.eye.distance(goal) - CLOSE).abs() < 1.0);
        });
    }

    #[test]
    fn a_lesson_allows_one_movement_at_a_time() {
        with_land(|land| {
            let (mut c, mut s) = (camera(), Steer::default());
            let mut w = World::new([0.0; 3], [1.0; 3]);
            w.steering = bw2_world::Steering::lesson(3);
            s.hold(Grip::Pivot, Some(Vec3::new(0.0, 0.0, 20.0)));
            s.drag(&mut c, (-50.0, 50.0), land, Some(&mut w));
            assert!((c.eye.y - 20.0).abs() < 1e-3 && c.eye.x.abs() > 1.0);
        });
    }
}
