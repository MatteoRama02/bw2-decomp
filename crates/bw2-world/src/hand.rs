//! La mano di chi gioca, come la vedono gli script.

use crate::{
    building::{Pull, Shake},
    tame::Press,
    thing::{ABODE, HEALTH, PITCH},
    Vec3, World,
};
use bw2_script::vm::Value;

/// Come si comporta un oggetto afferrato.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Person,
    Animal,
    Object,
    Tree,
}

#[derive(Debug, Clone, Default)]
pub struct Hand {
    pub position: Vec3,
    /// Oggetto indicato.
    pub over: Option<u32>,
    pub held: Option<u32>,
    /// Ultimo oggetto cliccato, finché uno script non lo dimentica.
    pub(crate) clicked: Option<u32>,
    /// Clic fatti finora, a vuoto o no.
    pub taps: u32,
    /// Uno script ha chiesto di lasciare ciò che è in mano.
    pub emptied: bool,
    /// Ultima pressione: su che cosa e quando.
    pub(crate) last: Option<(Option<u32>, f32)>,
    /// L'ultimo clic era doppio.
    pub(crate) twice: bool,
    /// Clic a mano ferma non ancora dimenticato, e se era doppio.
    pub(crate) tapped: Option<bool>,
    pub(crate) pressed: Option<Press>,
    /// Secondi di carezze; negativo subito dopo uno schiaffo.
    pub(crate) rubbed: f32,
    pub(crate) icon_shown: bool,
    /// Comando indicato dall'icona e variante.
    pub(crate) icon: (u32, u32),
    /// Pianta di un edificio in mano, e quella che si sta staccando.
    pub(crate) plan: Option<u32>,
    pub(crate) pull: Option<Pull>,
    pub(crate) shake: Shake,
    /// Cantiere che la mano sta costruendo.
    pub(crate) raising: Option<u32>,
    /// Comando che chi gioca sta usando.
    pub action: Option<u32>,
}

impl Hand {
    /// Porta una pianta, che non si comporta come un oggetto.
    pub fn planning(&self) -> bool {
        self.plan.is_some()
    }

    /// Vero subito dopo uno schiaffo.
    pub fn slapping(&self) -> bool {
        self.rubbed < 0.0
    }

    pub fn click(&mut self, id: u32) {
        self.clicked = Some(id);
    }

    /// Comando che uno script suggerisce, e la sua variante.
    pub fn hint(&self) -> Option<(u32, u32)> {
        self.icon_shown.then_some(self.icon)
    }
}

/// Velocità oltre la quale una persona che cade è stata lanciata, scelta a occhio.
const TOSS: f32 = 8.0;

impl World {
    /// Tiene un oggetto o, con una velocità, lo fa volare: finché non è libero non cammina.
    pub fn carry(&mut self, id: u32, position: Vec3, flying: Option<f32>) {
        if let Some(t) = self.things.get_mut(&id) {
            if flying.is_none() {
                t.hits = Default::default();
                // Preso in mano dimentica dove stava andando.
                t.walk = None;
            }
            t.carried = true;
            // Una persona appena appoggiata non è stata lanciata.
            t.flying = flying.filter(|&v| v > TOSS || !t.is_person());
            t.position = position;
        }
    }

    /// Quanto è inclinato, in gradi, un oggetto che si è mosso da solo.
    pub fn tip(&mut self, id: u32, degrees: f32) {
        if let Some(t) = self.things.get_mut(&id) {
            t.set_property(PITCH, Value::float(degrees), None);
        }
    }

    /// Un oggetto in volo ha toccato terra o qualcos'altro.
    pub fn touched(&mut self, id: u32, land: bool, thing: Option<u32>) {
        if let Some(t) = self.things.get_mut(&id) {
            t.hits.land |= land;
            t.hits.thing = thing.or(t.hits.thing);
        }
    }

    /// Toglie salute, a meno che uno script non lo vieti. Vero se ne muore.
    pub fn hurt(&mut self, id: u32, amount: f32) -> bool {
        let Some(t) = self.things.get_mut(&id).filter(|t| !t.safe) else {
            return false;
        };
        let left = (t.property(HEALTH).as_f32() - amount).max(0.0);
        t.set_property(HEALTH, Value::float(left), None);
        if t.is_dead() {
            (t.walk, t.act, t.tool) = (None, None, None);
        }
        t.is_dead()
    }

    /// Un colpo forte contro un edificio, nel punto dato.
    pub fn ram(&mut self, at: Vec3) {
        const REACH: f32 = 10.0;
        let flat = |p: Vec3| (p[0] - at[0]).hypot(p[2] - at[2]);
        let abodes = self.things.values_mut().filter(|t| t.kind == ABODE);
        let near = abodes.min_by(|a, b| flat(a.position).total_cmp(&flat(b.position)));
        if let Some(t) = near.filter(|t| !t.safe && flat(t.position) < REACH) {
            t.damaged = true;
        }
    }

    /// Affida un oggetto alla fisica, con la velocità data.
    pub fn launch(&mut self, id: u32, velocity: Vec3) {
        if let Some(t) = self.things.get_mut(&id) {
            t.launch = Some(velocity);
        }
    }

    /// Oggetti che uno script ha appena lanciato, con la loro velocità.
    pub fn launches(&mut self) -> Vec<(u32, Vec3)> {
        let things = self.things.iter_mut();
        things
            .filter_map(|(&id, t)| Some((id, t.launch.take()?)))
            .collect()
    }

    pub fn free(&mut self, id: u32) {
        if let Some(t) = self.things.get_mut(&id) {
            t.carried = false;
            t.flying = None;
        }
    }
}
