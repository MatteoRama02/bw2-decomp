//! La mano di chi gioca, come la vedono gli script.

use crate::{Vec3, World};

/// Come si comporta un oggetto afferrato.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Person,
    Animal,
    Object,
}

#[derive(Debug, Clone, Default)]
pub struct Hand {
    pub position: Vec3,
    /// Oggetto indicato.
    pub over: Option<u32>,
    pub held: Option<u32>,
    /// Ultimo oggetto cliccato, finché uno script non lo dimentica.
    pub(crate) clicked: Option<u32>,
    /// Uno script ha chiesto di lasciare ciò che è in mano.
    pub emptied: bool,
    pub(crate) icon_shown: bool,
    /// Comando indicato dall'icona e variante.
    pub(crate) icon: (u32, u32),
}

impl Hand {
    pub fn click(&mut self, id: u32) {
        self.clicked = Some(id);
    }

    /// Uno script suggerisce di premere il tasto con cui si afferra.
    pub fn suggests_press(&self) -> bool {
        self.icon_shown && self.icon == (1, 0)
    }
}

impl World {
    /// Tiene un oggetto o, con una velocità, lo fa volare: finché non è libero non cammina.
    pub fn carry(&mut self, id: u32, position: Vec3, flying: Option<f32>) {
        if let Some(t) = self.things.get_mut(&id) {
            t.carried = true;
            t.flying = flying;
            t.position = position;
        }
    }

    pub fn free(&mut self, id: u32) {
        if let Some(t) = self.things.get_mut(&id) {
            t.carried = false;
            t.flying = None;
        }
    }
}
