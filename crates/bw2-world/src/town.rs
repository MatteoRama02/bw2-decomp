//! La città: abitanti, scorte e mestieri. Le quantità sono scelte a occhio, non quelle del gioco.

use crate::{distance, fixture::Placed, thing, Act, Thing, Vec3, World};

/// Mestieri dei Discepoli, come li numerano gli script; 4 è chi procrea, 5 chi costruisce.
pub const FARMER: u32 = 1;
pub const FORESTER: u32 = 2;
/// Risorse, come le numerano gli script.
pub(crate) const FOOD: u32 = 0;
pub(crate) const WOOD: u32 = 1;
/// Magazzino, fra i tipi di edificio.
const STORAGE: u32 = 7;
/// Sottotipo del grano in mano: lo riconosce il tutorial dell'isola 3.
const GRAIN: u32 = 12;

/// Grano di una manciata: all'inizio, al secondo tenendo premuto, e al massimo.
const HANDFUL: (f32, f32, f32) = (60.0, 150.0, 400.0);
/// Legno di un albero a grandezza naturale.
const TREE_WOOD: f32 = 400.0;
/// Quanto porta al Magazzino chi lavora, a ogni viaggio, e quanti secondi ci mette.
const LOAD: f32 = 25.0;
const SHIFT: f32 = 10.0;
/// Fin dove una cosa lasciata cadere finisce nel Magazzino.
const PIT: f32 = 9.0;
/// Fin dove una spiga o un albero sono a portata.
const FURROW: f32 = 3.5;
const TRUNK: f32 = 5.0;

/// A che punto è un Discepolo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Labour {
    Going,
    /// Lavora fino a quell'istante.
    Working(f32),
    Carrying,
}

/// Il mestiere e il posto in cui è stato assegnato.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Trade {
    pub kind: u32,
    pub place: Vec3,
    pub labour: Option<Labour>,
}

fn flat(a: Vec3, b: Vec3) -> f32 {
    distance([a[0], 0.0, a[2]], [b[0], 0.0, b[2]])
}

impl World {
    /// Fa entrare qualcuno in una città; falso se non è una città.
    pub(crate) fn join(&mut self, member: u32, town: u32) -> bool {
        let town = self.things.get(&town);
        let number = town.filter(|t| t.kind == thing::TOWN).and_then(|t| t.town);
        if let (Some(_), Some(t)) = (number, self.things.get_mut(&member)) {
            t.town = number;
        }
        number.is_some()
    }

    /// Abitanti in vita, se è una città.
    pub(crate) fn population(&self, town: u32) -> Option<usize> {
        let town = self.things.get(&town)?;
        let number = town.town.filter(|_| town.kind == thing::TOWN)?;
        let lives = |t: &&Thing| t.is_person() && t.town == Some(number) && !t.is_dead();
        Some(self.things.values().filter(lives).count())
    }

    /// Discepoli di una città con un certo mestiere.
    pub(crate) fn disciples(&self, trade: u32, town: u32) -> usize {
        let number = self.things.get(&town).and_then(|t| t.town);
        let works = |t: &&Thing| {
            t.is_person()
                && !t.is_dead()
                && t.town == number
                && t.trade.as_ref().is_some_and(|j| j.kind == trade)
        };
        let people = self.things.values().filter(works);
        number.map_or(0, |_| people.count())
    }

    /// Adulto più vicino che non faccia già un certo mestiere.
    pub(crate) fn adult_near(&self, at: Vec3, reach: f32, busy: u32) -> Option<u32> {
        let free = self.things.iter().filter(|(_, t)| {
            t.kind == thing::VILLAGER
                && !t.limbo
                && !t.is_dead()
                && (busy == 0 || t.trade.as_ref().is_none_or(|j| j.kind != busy))
        });
        free.map(|(&id, t)| (flat(t.position, at), id))
            .filter(|(d, _)| *d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// Mestiere di qualcuno; per chi è in mano, quello che avrebbe lasciandolo lì.
    pub(crate) fn trade_of(&self, id: u32) -> u32 {
        if self.hand.held == Some(id) {
            return self.trade_at(self.hand.position).unwrap_or(0);
        }
        let trade = self.things.get(&id).and_then(|t| t.trade.as_ref());
        trade.map_or(0, |t| t.kind)
    }

    fn trade_at(&self, at: Vec3) -> Option<u32> {
        if self.in_field(at) {
            return Some(FARMER);
        }
        self.tree_near(at, TRUNK).map(|_| FORESTER)
    }

    /// Vero fra le spighe di un campo.
    fn in_field(&self, at: Vec3) -> bool {
        let adopted = self.things.values().filter(|t| t.kind == thing::FIELD);
        let mut adopted = adopted.flat_map(|t| {
            let place = |c: &Vec3| std::array::from_fn(|i| t.position[i] + c[i]);
            t.copies.iter().map(place).chain([t.position])
        });
        let fixtures = self.fixtures.iter().filter(|f| f.kind == thing::FIELD);
        let mut wild = fixtures.flat_map(|f| f.parts.iter().map(|(_, p)| [p[0], p[1], p[2]]));
        adopted.any(|p| flat(p, at) < FURROW) || wild.any(|p| flat(p, at) < FURROW)
    }

    fn tree_near(&self, at: Vec3, reach: f32) -> Option<Vec3> {
        let standing = |t: &&Thing| t.kind == thing::TREE && !t.carried && !t.falling();
        let grown = self.things.values().filter(standing).map(|t| t.position);
        let wild = self.fixtures.iter().filter(|f| f.kind == thing::TREE);
        grown
            .chain(wild.map(|f| f.position))
            .map(|p| (flat(p, at), p))
            .filter(|(d, _)| *d < reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, p)| p)
    }

    /// Il Magazzino vicino a un punto, di qualunque città.
    fn storage_near(&mut self, at: Vec3) -> Option<u32> {
        let near = |t: &Thing| t.building == Some(STORAGE) && flat(t.position, at) < PIT;
        let known = self.things.iter().find(|(_, t)| near(t)).map(|(&id, _)| id);
        known.or_else(|| {
            let near =
                |f: &crate::Fixture| f.building == Some(STORAGE) && flat(f.position, at) < PIT;
            let i = self.fixtures.iter().position(near)?;
            Some(self.adopt(i))
        })
    }

    /// Le scorte di una città stanno nel suo Magazzino, se ne ha uno.
    pub(crate) fn larder(&mut self, id: u32) -> u32 {
        let town = self.things.get(&id).is_some_and(|t| t.kind == thing::TOWN);
        let storage = town.then(|| self.building(STORAGE, id, 1.0)).flatten();
        storage.unwrap_or(id)
    }

    /// Chi gioca coglie il grano da un campo: nasce una manciata da tenere in mano.
    pub fn reap(&mut self, field: u32) -> Option<u32> {
        let field = self.things.get(&field)?.kind == thing::FIELD;
        if !field || !self.in_field(self.hand.position) {
            return None;
        }
        let mut grain = Thing::new(thing::MOBILE, GRAIN, self.hand.position);
        grain.mesh = Some("m_genericgrainpile".to_owned());
        grain.store(FOOD, HANDFUL.0);
        let id = self.new_id().bits;
        self.things.insert(id, grain);
        Some(id)
    }

    /// Un albero dell'isola sradicato dalla mano: da ora anche gli script lo vedono.
    pub fn uprooted(&mut self, (model, [x, y, z, scale, ..]): &Placed) -> u32 {
        let mut tree = Thing::new(thing::TREE, 0, [*x, *y, *z]);
        tree.mesh = Some(model.clone());
        tree.set_property(thing::SCALE, bw2_script::vm::Value::float(*scale), None);
        let id = self.new_id().bits;
        self.things.insert(id, tree);
        id
    }

    /// Finché il grano resta sopra il campo la manciata cresce.
    pub(crate) fn gather(&mut self, dt: f32) {
        let Some(id) = self.hand.held.filter(|_| self.in_field(self.hand.position)) else {
            return;
        };
        if let Some(t) = self.things.get_mut(&id).filter(|t| t.is_grain()) {
            let room = HANDFUL.2 - t.stored(FOOD);
            t.store(FOOD, (HANDFUL.1 * dt).min(room.max(0.0)));
        }
    }

    /// La mano lascia ciò che teneva: cibo e legno nel Magazzino, le persone al lavoro.
    pub(crate) fn put_down(&mut self) {
        let Some(id) = self.hand.held.take() else {
            return;
        };
        let at = self.hand.position;
        let Some(t) = self.things.get(&id) else {
            return;
        };
        let load = match t.kind {
            thing::TREE => (WOOD, TREE_WOOD * t.scale()),
            _ if t.is_grain() => (FOOD, t.stored(FOOD)),
            thing::VILLAGER if !t.is_dead() => {
                let kind = self.trade_at(at);
                let labour = None;
                if let Some(t) = self.things.get_mut(&id) {
                    t.trade = kind.map(|kind| Trade {
                        kind,
                        place: at,
                        labour,
                    });
                    t.tool = None;
                }
                return;
            }
            _ => return,
        };
        if let Some(storage) = self.storage_near(at) {
            if let Some(s) = self.things.get_mut(&storage) {
                s.store(load.0, load.1);
            }
            self.remove(id);
        }
    }

    /// I Discepoli che nessuno script comanda vanno al lavoro e portano ciò che raccolgono.
    pub(crate) fn toil(&mut self) {
        let idle = |t: &Thing| {
            t.trade.is_some() && !t.scripted && !t.carried && !t.is_dead() && t.walk.is_none()
        };
        let workers: Vec<u32> = self
            .things
            .iter()
            .filter(|(_, t)| idle(t))
            .map(|(&id, _)| id)
            .collect();
        for id in workers {
            self.labour(id);
        }
    }

    fn labour(&mut self, id: u32) {
        let Some(t) = self.things.get(&id) else {
            return;
        };
        let (Some(trade), here, town) = (t.trade.clone(), t.position, t.town) else {
            return;
        };
        let (clip, tool, load) = match trade.kind {
            FARMER => ("a_p_farmer_harvesting", "m_genericscythe", FOOD),
            _ => ("a_p_chopping_tree", "m_genericaxe", WOOD),
        };
        let next = match trade.labour {
            None => {
                let mut to = trade.place;
                if trade.kind == FARMER {
                    to[0] += self.random(-4.0, 4.0);
                    to[2] += self.random(-4.0, 4.0);
                } else if let Some(tree) = self.tree_near(to, 60.0) {
                    // Accanto al tronco, non dentro.
                    let away = flat(here, tree).max(0.1);
                    to = std::array::from_fn(|i| tree[i] + (here[i] - tree[i]) / away * 1.2);
                }
                self.send(id, to);
                Labour::Going
            }
            Some(Labour::Going) => {
                if let Some(t) = self.things.get_mut(&id) {
                    t.act = Some(Act {
                        clip: clip.to_owned(),
                        time: 0.0,
                        loops: -1.0,
                    });
                    t.tool = Some(tool);
                }
                Labour::Working(self.clock + SHIFT)
            }
            Some(Labour::Working(end)) if self.clock < end => return,
            Some(Labour::Working(_)) => {
                let storage = self.storage_of(town).and_then(|s| self.things.get(&s));
                let Some(to) = storage.map(|s| s.door.unwrap_or(s.position)) else {
                    return;
                };
                self.send(id, to);
                Labour::Carrying
            }
            Some(Labour::Carrying) => {
                let storage = self.storage_of(town);
                if let Some(s) = storage.and_then(|s| self.things.get_mut(&s)) {
                    s.store(load, LOAD);
                }
                self.set_labour(id, None);
                return;
            }
        };
        self.set_labour(id, Some(next));
    }

    fn set_labour(&mut self, id: u32, labour: Option<Labour>) {
        let trade = self.things.get_mut(&id).and_then(|t| t.trade.as_mut());
        if let Some(t) = trade {
            t.labour = labour;
        }
    }

    fn storage_of(&mut self, town: Option<u32>) -> Option<u32> {
        let town = self.town(town?)?;
        self.building(STORAGE, town, 1.0)
    }
}

impl Thing {
    fn is_grain(&self) -> bool {
        self.kind == thing::MOBILE && self.sub_kind == GRAIN && self.stored(FOOD) > 0.0
    }
}
