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
}

impl Hand {
    pub fn click(&mut self, id: u32) {
        self.clicked = Some(id);
    }
}

impl World {
    /// Tiene o lancia un oggetto: finché non è libero non cammina.
    pub fn carry(&mut self, id: u32, position: Vec3) {
        if let Some(t) = self.things.get_mut(&id) {
            t.carried = true;
            t.position = position;
        }
    }

    pub fn free(&mut self, id: u32) {
        if let Some(t) = self.things.get_mut(&id) {
            t.carried = false;
        }
    }
}
