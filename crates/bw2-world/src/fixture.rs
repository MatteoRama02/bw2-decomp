//! Case, alberi e campi già sull'isola: gli script li cercano e da allora li comandano.

use crate::{distance, thing, Thing, Vec3, World};

/// Un modello posato: nome, poi posizione, scala, coseno e seno della rotazione.
pub type Placed = (String, [f32; 6]);

#[derive(Debug, Clone)]
pub struct Fixture {
    /// Tipo per gli script.
    pub kind: u32,
    pub position: Vec3,
    /// Avanzamento dei lavori, da 0 a 1.
    pub built: f32,
    pub door: Option<Vec3>,
    pub parts: Vec<Placed>,
}

/// Valore che negli script sta per "qualunque sottotipo".
const ANY: u32 = 5000;

impl World {
    /// L'oggetto più vicino a un punto, fra quelli degli script e quelli dell'isola.
    pub(crate) fn call(
        &mut self,
        kind: u32,
        sub: u32,
        at: Vec3,
        reach: f32,
        fresh: bool,
    ) -> Option<u32> {
        let flat = |p: Vec3| distance([p[0], 0.0, p[2]], [at[0], 0.0, at[2]]);
        let things = self.things.iter().filter(|(_, t)| {
            t.kind == kind
                && !t.limbo
                && !(fresh && t.called)
                && !t.falling()
                && (sub == ANY || t.sub_kind == sub)
        });
        let thing = things
            .map(|(&id, t)| (flat(t.position), id))
            .filter(|(d, _)| *d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let limit = thing.map_or(reach, |(d, _)| d);
        // Il sottotipo degli oggetti dell'isola non è noto: si trovano solo se va bene chiunque.
        let fixtures = self.fixtures.iter().enumerate();
        let fixture = fixtures
            .filter(|(_, f)| f.kind == kind && sub == ANY)
            .map(|(i, f)| (flat(f.position), i))
            .filter(|(d, _)| *d <= limit)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let id = match fixture {
            Some((_, i)) => self.adopt(i),
            None => thing?.1,
        };
        self.things.get_mut(&id)?.called = true;
        Some(id)
    }

    fn adopt(&mut self, i: usize) -> u32 {
        let f = self.fixtures.swap_remove(i);
        let id = self.new_id().bits;
        self.things.insert(id, Thing::from_fixture(f));
        self.detach();
        id
    }

    /// Chi non è più com'era sull'isola va disegnato a parte: qui si dice cosa togliere.
    pub(crate) fn detach(&mut self) {
        for t in self.things.values_mut() {
            if t.still.is_some() && t.changed() {
                self.taken.extend(t.still.take().unwrap_or_default());
            }
        }
    }

    /// Oggetti dell'isola da non disegnare più dall'ultima volta.
    pub fn taken(&mut self) -> Vec<Placed> {
        std::mem::take(&mut self.taken)
    }

    /// La mano ha portato via qualcosa: gli script non lo trovano più lì.
    pub fn forget(&mut self, (model, instance): &Placed) {
        self.fixtures.retain(|f| {
            let same = |(m, i): &Placed| m == model && i == instance;
            !f.parts.iter().any(same)
        });
    }

    pub(crate) fn remove(&mut self, id: u32) {
        if let Some(t) = self.things.remove(&id) {
            self.taken.extend(t.still.unwrap_or_default());
        }
    }
}

impl Thing {
    fn from_fixture(f: Fixture) -> Self {
        let mut t = Self::new(f.kind, 0, f.position);
        t.door = f.door;
        t.set_property(thing::BUILT, bw2_script::vm::Value::float(f.built), None);
        if let Some((model, [.., scale, cos, sin])) = f.parts.first() {
            t.mesh = Some(model.clone());
            t.facing = [*sin, -cos];
            t.set_property(thing::SCALE, bw2_script::vm::Value::float(*scale), None);
        }
        // Un campo è fatto di più pezzi uguali.
        if f.parts.len() > 1 {
            let offset = |(_, i): &Placed| std::array::from_fn(|k| i[k] - f.position[k]);
            t.copies = f.parts.iter().map(offset).collect();
        }
        // I cantieri non erano disegnati.
        t.still = (f.built >= 1.0).then_some(f.parts);
        t.home = f.position;
        t
    }

    fn changed(&self) -> bool {
        // Solo gli edifici hanno parti che si disegnano meglio da ferme, come i cortili.
        self.kind != thing::ABODE || self.position != self.home || self.rise() < 1.0 || self.limbo
    }
}
