//! Oggetti e personaggi creati dagli script.

use crate::Vec3;
use bw2_script::vm::Value;
use std::collections::{BTreeMap, HashMap};

/// Proprietà il cui valore iniziale non è zero.
const HEALTH: u32 = 1;
const SCALE: u32 = 8;
/// Passo di chi cammina, in unità al secondo: quello dell'animazione maschile normale.
const WALK_SPEED: f32 = 1.4;
/// Gli script danno a persone e animali una quota imprecisa, a volte metri sotto il terreno.
/// Chi è sepolto sale in superficie; chi è sospeso scende solo se manca meno di così,
/// altrimenti sta su qualcos'altro.
const SETTLE: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipInfo {
    pub seconds: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Act {
    pub clip: String,
    pub start: f32,
    /// Ripetizioni; un numero negativo vuol dire senza fine.
    pub loops: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Walk {
    pub to: Vec3,
    pub since: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    pub kind: u32,
    pub sub_kind: u32,
    pub position: Vec3,
    /// Direzione dello sguardo sul piano, lunga 1.
    pub facing: [f32; 2],
    pub(crate) properties: BTreeMap<u32, Value>,
    pub(crate) act: Option<Act>,
    pub(crate) walk: Option<Walk>,
}

impl Thing {
    pub(crate) fn new(kind: u32, sub_kind: u32, position: Vec3) -> Self {
        Self {
            kind,
            sub_kind,
            position,
            facing: [0.0, -1.0],
            properties: BTreeMap::new(),
            act: None,
            walk: None,
        }
    }

    pub(crate) fn settle(&mut self, ground: f32) {
        if (4..=6).contains(&self.kind) && self.position[1] - ground < SETTLE {
            self.position[1] = ground;
        }
    }

    pub(crate) fn property(&self, id: u32) -> Value {
        self.properties.get(&id).copied().unwrap_or(match id {
            HEALTH | SCALE => Value::float(1.0),
            _ => Value::ZERO,
        })
    }

    pub fn scale(&self) -> f32 {
        self.property(SCALE).as_f32()
    }

    /// Animazione chiesta dallo script, con l'istante d'inizio.
    pub fn animation(&self) -> Option<(&str, f32)> {
        self.act.as_ref().map(|a| (a.clip.as_str(), a.start))
    }

    /// Istante in cui ha iniziato a camminare, se sta camminando.
    pub fn walking_since(&self) -> Option<f32> {
        self.walk.as_ref().map(|w| w.since)
    }

    pub(crate) fn busy(&self) -> bool {
        self.walk.is_some() || self.act.as_ref().is_some_and(|a| a.loops >= 0.0)
    }

    pub(crate) fn face(&mut self, to: Vec3) {
        let (x, z) = (to[0] - self.position[0], to[2] - self.position[2]);
        let length = x.hypot(z);
        if length > 1e-3 {
            self.facing = [x / length, z / length];
        }
    }

    pub(crate) fn advance(
        &mut self,
        dt: f32,
        now: f32,
        clips: &HashMap<String, ClipInfo>,
        ground: Option<&dyn Fn(f32, f32) -> f32>,
    ) {
        if let Some(a) = &self.act {
            let seconds = clips.get(&a.clip).map_or(0.0, |c| c.seconds);
            if a.loops >= 0.0 && now - a.start >= seconds * a.loops {
                self.act = None;
            }
        }
        if let Some(to) = self.walk.as_ref().map(|w| w.to) {
            self.face(to);
            let (x, z) = (to[0] - self.position[0], to[2] - self.position[2]);
            let (left, step) = (x.hypot(z), WALK_SPEED * dt);
            if left <= step {
                self.position = to;
                self.walk = None;
            } else {
                self.position[0] += self.facing[0] * step;
                self.position[2] += self.facing[1] * step;
                self.position[1] = match ground {
                    Some(ground) => ground(self.position[0], self.position[2]),
                    None => self.position[1] + (to[1] - self.position[1]) * step / left,
                };
            }
        }
    }
}
