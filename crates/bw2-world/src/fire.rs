//! Il fuoco: chi brucia, le palle di fuoco e le pozze di lava.
//!
//! La durata viene dalla riga `FIRE` di `GameBalanceMiracle.txt`, con la colonna riconosciuta dal
//! valore. Danni, velocità e distanze sono scelti a occhio.

use crate::{thing, town::flat, Thing, Vec3, World};

/// Secondi prima che un fuoco si spenga da solo.
const LASTS: f32 = 30.0;
/// Secondi che servono al fuoco per uccidere una persona, e per distruggere il resto.
const KILLS: f32 = 10.0;
const RUINS: f32 = 60.0;
/// Velocità di una palla di fuoco, e quanto la tira giù la terra.
const THROW: f32 = 14.0;
const GRAVITY: f32 = 12.0;
/// Fin dove dà fuoco una palla che cade, e fin dove scotta una pozza grande 1.
const SPLASH: f32 = 3.0;
const EDGE: f32 = 0.5;
/// Secondi che dura lo scoppio.
const BURST: f32 = 2.0;
/// Numero della magia del fuoco: la riga della tabella dei miracoli.
pub(crate) const FIRE: u32 = 5;

/// Un fuoco acceso.
#[derive(Debug, Clone)]
pub(crate) struct Blaze {
    until: f32,
    /// Effetto visivo attaccato.
    flames: u32,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Fire {
    /// Palle in volo: l'effetto e la velocità.
    balls: Vec<(u32, Vec3)>,
    /// Pozze di lava: dove e quanto sono larghe.
    puddles: Vec<(Vec3, f32)>,
}

impl World {
    /// Dà fuoco a qualcosa, se uno script non lo vieta. Chi brucia già ricomincia da capo.
    pub(crate) fn ignite(&mut self, id: u32) {
        let until = self.clock + LASTS;
        let Some(t) = self.things.get_mut(&id).filter(|t| !t.fireproof) else {
            return;
        };
        if let Some(b) = &mut t.blaze {
            b.until = until;
            return;
        }
        let flames = match t.kind {
            _ if t.is_person() => "gp_s_fire_vil.ves",
            thing::TREE => "gp_s_fire_tree.ves",
            thing::ABODE => "gp_s_fire_mbuilding.ves",
            _ => "gp_s_fire_sbuilding.ves",
        };
        let mut flames = Thing::effect(flames, t.position, 1.0);
        if let Some(e) = &mut flames.effect {
            e.host = Some(id);
        }
        let effect = self.new_id().bits;
        self.things.insert(effect, flames);
        if let Some(t) = self.things.get_mut(&id) {
            t.blaze = Some(Blaze {
                until,
                flames: effect,
            });
        }
    }

    pub(crate) fn douse(&mut self, id: u32) {
        let blaze = self.things.get_mut(&id).and_then(|t| t.blaze.take());
        blaze.into_iter().for_each(|b| self.remove(b.flames));
    }

    /// Lancia una palla di fuoco da un punto verso un altro; restituisce il suo effetto.
    pub(crate) fn fireball(&mut self, from: Vec3, toward: Vec3) -> u32 {
        let way: Vec3 = std::array::from_fn(|i| toward[i] - from[i]);
        let far = way.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.01);
        let ball = Thing::effect("ev_s_fireball.ves", from, 1.0);
        let id = self.new_id().bits;
        self.things.insert(id, ball);
        self.fire.balls.push((id, way.map(|v| v / far * THROW)));
        id
    }

    pub(crate) fn puddle(&mut self, at: Vec3, size: f32) {
        self.fire.puddles.push((at, size));
    }

    /// Un momento della vita dei fuochi.
    pub(crate) fn burn(&mut self, dt: f32) {
        let dt = dt * self.speed;
        self.fly_balls(dt);
        self.scald();
        let lit = self.things.iter();
        let lit = lit.filter_map(|(&id, t)| Some((id, t.blaze.as_ref()?.until)));
        for (id, until) in lit.collect::<Vec<_>>() {
            let t = &self.things[&id];
            if self.clock >= until || t.is_dead() {
                self.douse(id);
                continue;
            }
            // La Creatura non può ancora morire.
            if t.unscathed || t.creature.is_some() {
                continue;
            }
            let person = t.is_person();
            let dead = self.hurt(id, dt / if person { KILLS } else { RUINS });
            if dead && person {
                self.fell(id);
            }
        }
    }

    fn fly_balls(&mut self, dt: f32) {
        let mut balls = std::mem::take(&mut self.fire.balls);
        balls.retain_mut(|(id, v)| {
            let Some(at) = self.things.get(id).map(|t| t.position) else {
                return false;
            };
            v[1] -= GRAVITY * dt;
            let to: Vec3 = std::array::from_fn(|i| at[i] + v[i] * dt);
            let ground = self.on_ground([to[0], 0.0, to[2]]);
            if v[1] < 0.0 && to[1] <= ground[1] {
                self.remove(*id);
                self.burst(ground);
                return false;
            }
            if let Some(t) = self.things.get_mut(id) {
                t.position = to;
            }
            true
        });
        self.fire.balls.append(&mut balls);
    }

    fn burst(&mut self, at: Vec3) {
        let mut blast = Thing::effect("ev_s_lavaexplosion.ves", at, 1.0);
        if let Some(e) = &mut blast.effect {
            e.ends = Some(self.clock + BURST);
        }
        let id = self.new_id().bits;
        self.things.insert(id, blast);
        self.kindle(at, SPLASH);
    }

    /// Chi cammina nella lava prende fuoco.
    fn scald(&mut self) {
        for (at, size) in self.fire.puddles.clone() {
            self.kindle(at, size * EDGE);
        }
    }

    fn kindle(&mut self, at: Vec3, reach: f32) {
        let burns = |t: &Thing| {
            let kind = t.is_person() || matches!(t.kind, thing::TREE | thing::ABODE);
            kind && !(t.carried || t.limbo || t.is_dead() || t.blaze.is_some())
        };
        let near = self.things.iter().filter(|(_, t)| burns(t));
        let near = near.filter(|(_, t)| flat(t.position, at) < reach);
        let near: Vec<u32> = near.map(|(&id, _)| id).collect();
        near.into_iter().for_each(|id| self.ignite(id));
    }

    /// Salute rimasta, per le prove.
    #[cfg(test)]
    fn health(&self, id: u32) -> f32 {
        self.things[&id].property(thing::HEALTH).as_f32()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fireball_falls_and_burns_who_is_there() {
        let mut w = World::new([0.0; 3], [0.0, 0.0, 1.0]);
        w.ground = Some(Box::new(|_, _| 0.0));
        w.settle(22, false, [14.0, 0.0], Some(3));
        let man = *w.things.keys().next().expect("qualcuno");
        w.fireball([0.0; 3], [5.0, 5.0, 0.0]);
        (0..40).for_each(|_| w.advance(0.05));
        assert!(w.fire.balls.is_empty());
        // 14 m/s a 45 gradi arrivano a circa 16 metri.
        assert!(w.things[&man].blaze.is_some());
        assert!(w.health(man) < 1.0);
        (0..240).for_each(|_| w.advance(0.05));
        assert!(w.things.get(&man).is_none_or(Thing::is_dead));
    }
}
