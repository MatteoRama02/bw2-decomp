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
    /// Città a cui appartiene; per una città, il suo numero.
    pub town: Option<u32>,
    /// Tipo di edificio, quando è noto.
    pub building: Option<u32>,
    pub door: Option<Vec3>,
    pub parts: Vec<Placed>,
}

/// Valore che negli script sta per "qualunque sottotipo".
pub(crate) const ANY: u32 = 5000;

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
        // Il sottotipo si conosce solo per alcuni edifici; gli altri si trovano se va bene chiunque.
        let fixtures = self.fixtures.iter().enumerate();
        let fixture = fixtures
            .filter(|(_, f)| f.kind == kind && (sub == ANY || f.building == Some(sub)))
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

    /// La città con un certo numero.
    pub(crate) fn town(&mut self, number: u32) -> Option<u32> {
        self.first(|t| t.kind == thing::TOWN && t.town == Some(number))
            .or_else(|| {
                let same = |f: &Fixture| f.kind == thing::TOWN && f.town == Some(number);
                let i = self.fixtures.iter().position(same)?;
                Some(self.adopt(i))
            })
    }

    /// Un oggetto di una città; con `fresh` solo se nessuno script l'ha già trovato.
    pub(crate) fn call_in(&mut self, kind: u32, town: u32, fresh: bool) -> Option<u32> {
        let town = self.things.get(&town)?.town?;
        let of = Some(town);
        let id = self
            .first(|t| t.kind == kind && t.town == of && !(fresh && t.called))
            .or_else(|| {
                let same = |f: &Fixture| f.kind == kind && f.town == of;
                let i = self.fixtures.iter().position(same)?;
                Some(self.adopt(i))
            })?;
        self.things.get_mut(&id)?.called = true;
        Some(id)
    }

    /// Un cantiere di una città, costruito al massimo fino al punto chiesto.
    pub(crate) fn unfinished(&self, building: u32, town: u32, built: f32) -> Option<u32> {
        let town = self.things.get(&town)?.town;
        let under = |t: &Thing| t.property(thing::BUILT).as_f32() <= built;
        self.first(|t| t.building == Some(building) && t.town == town && t.is_site() && under(t))
    }

    /// Apre il cantiere di un edificio previsto in un gruppo; quando sono finiti, niente.
    pub(crate) fn begin(&mut self, town: u32, building: u32, group: u32) -> Option<u32> {
        let town = Some(self.number(town)?);
        let same =
            |(g, f): &(u32, Fixture)| *g == group && f.town == town && f.building == Some(building);
        let i = self.plans.iter().position(same)?;
        let (_, f) = self.plans.remove(i);
        let id = self.new_id().bits;
        self.things.insert(id, Thing::from_fixture(f));
        Some(id)
    }

    /// Un edificio di una città, costruito almeno fino al punto chiesto.
    pub(crate) fn building(&mut self, building: u32, town: u32, built: f32) -> Option<u32> {
        let town = self.things.get(&town)?.town?;
        let (of, building) = (Some(town), Some(building));
        let ready = |t: &Thing| t.property(thing::BUILT).as_f32() >= built;
        self.first(|t| t.building == building && t.town == of && ready(t))
            .or_else(|| {
                let same = |f: &Fixture| f.building == building && f.town == of && f.built >= built;
                let i = self.fixtures.iter().position(same)?;
                Some(self.adopt(i))
            })
    }

    fn first(&self, test: impl Fn(&Thing) -> bool) -> Option<u32> {
        let found = self.things.iter().find(|(_, t)| !t.limbo && test(t));
        found.map(|(&id, _)| id)
    }

    pub(crate) fn adopt(&mut self, i: usize) -> u32 {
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
        let mut t = Self::new(f.kind, f.building.unwrap_or(0), f.position);
        t.door = f.door;
        (t.town, t.building) = (f.town, f.building);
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
