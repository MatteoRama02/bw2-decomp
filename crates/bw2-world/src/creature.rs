//! Le creature: specie, crescita, indole e animazioni indicate per numero.

use crate::{camera::Glide, thing::ClipInfo};
use std::collections::HashMap;

/// La creatura di chi gioca, e quella comandata solo dagli script.
const TRAINED: u32 = 12;
const PUPPET: u32 = 45;
/// Al posto della specie: la stessa scelta da chi gioca.
pub(crate) const CHOSEN: u32 = 9;
/// Modelli nell'ordine del gioco, quanto sono alti e la statura rispetto alla scimmia. Quella
/// di tigre, lupo e leone è a occhio: così entrano nelle inquadrature della loro scena.
const SPECIES: [(&str, f32, f32); 5] = [
    ("bape", 39.2, 1.0),
    ("bcow", 52.1, 1.0),
    ("btiger", 84.6, 0.65),
    ("bwolf", 84.1, 0.65),
    ("blion", 84.6, 0.65),
];
/// La tigre era riservata all'edizione speciale.
const SPECIAL: u32 = 2;
/// Altezza di una creatura appena nata e quanto può ancora crescere, da `GameBalanceCreature.txt`.
const NEWBORN: f32 = 4.05;
const GROWTH: f32 = 7.5;
/// Gradi al secondo di chi si gira sul posto: scelti a occhio.
const TURN: f32 = 150.0;

pub(crate) fn is_creature(kind: u32) -> bool {
    matches!(kind, TRAINED | PUPPET)
}

pub(crate) fn available(species: u32) -> bool {
    species != SPECIAL && (species as usize) < SPECIES.len()
}

#[derive(Debug, Clone)]
pub struct Creature {
    pub model: &'static str,
    /// Unità del modello per ogni metro.
    units: f32,
    /// Nell'ordine degli script: indole (da -1, cattiva, a 1), peso, forza e crescita.
    traits: [Glide<1>; 4],
    /// Metri al secondo per ogni unità di scala, al passo e di corsa.
    pace: [f32; 2],
    pub(crate) runs: bool,
    /// Direzione verso cui si sta girando.
    pub(crate) toward: Option<[f32; 2]>,
}

impl Creature {
    pub(crate) fn new(species: u32, clips: &HashMap<String, ClipInfo>) -> Self {
        let (model, height, stature) = *SPECIES.get(species as usize).unwrap_or(&SPECIES[0]);
        let pace = |name| {
            let clip = clips.get(&format!("{model}/n_move_{name}"));
            clip.map_or(0.0, |c| c.distance / c.seconds.max(0.1))
        };
        Self {
            model,
            units: height / stature,
            traits: [0.0, 0.5, 0.5, 0.0].map(|v| Glide::still([v])),
            pace: [pace("walk"), pace("run")],
            runs: false,
            toward: None,
        }
    }

    pub(crate) fn change(&mut self, which: u32, to: f32, seconds: f32) {
        if let Some(t) = self.traits.get_mut(which as usize) {
            t.go([to], seconds, (0.0, 0.0));
        }
    }

    fn value(&self, which: usize) -> f32 {
        self.traits[which].value()[0]
    }

    /// Da -1, cattiva, a 1, buona.
    pub fn virtue(&self) -> f32 {
        self.value(0).clamp(-1.0, 1.0)
    }

    /// Ingrandimento del modello.
    pub(crate) fn scale(&self) -> f32 {
        (NEWBORN + GROWTH * self.value(3).clamp(0.0, 1.0)) / self.units
    }

    /// Velocità a cui i piedi non scivolano.
    pub(crate) fn speed(&self) -> Option<f32> {
        let pace = self.pace[usize::from(self.runs)] * self.scale();
        (pace > 0.0).then_some(pace)
    }

    /// Nome dell'animazione per stare fermi o per muoversi.
    pub fn clip(&self, walking: bool) -> String {
        let name = match (walking, self.runs) {
            (false, _) => "stand",
            (true, false) => "walk",
            (true, true) => "run",
        };
        format!("{}/n_move_{name}", self.model)
    }

    pub(crate) fn advance(&mut self, dt: f32, facing: &mut [f32; 2]) {
        self.traits.iter_mut().for_each(|t| t.advance(dt));
        let Some(to) = self.toward else { return };
        let (now, goal) = (facing[0].atan2(facing[1]), to[0].atan2(to[1]));
        let left = (goal - now + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        let step = TURN.to_radians() * dt;
        if left.abs() <= step {
            (*facing, self.toward) = (to, None);
        } else {
            let (sin, cos) = (now + step.copysign(left)).sin_cos();
            *facing = [sin, cos];
        }
    }
}
