//! La città: abitanti, scorte e mestieri. Le quantità sono scelte a occhio, non quelle del gioco.

use crate::{distance, fixture::Placed, thing, Thing, Vec3, World};

/// Mestieri dei Discepoli, come li numerano gli script.
pub const FARMER: u32 = 1;
pub const FORESTER: u32 = 2;
/// Nessuno script lo nomina: è il numero libero fra il taglialegna e il costruttore.
pub const MINER: u32 = 3;
pub const BUILDER: u32 = 4;
pub const BREEDER: u32 = 5;
/// Chi dà una mano a un cantiere senza essere un Discepolo: per gli script non ha mestiere.
pub(crate) const HELPER: u32 = u32::MAX;
/// Risorse, come le numerano gli script.
pub(crate) const FOOD: u32 = 0;
pub(crate) const WOOD: u32 = 1;
pub(crate) const ORE: u32 = 2;
/// Magazzino, fra i tipi di edificio.
const STORAGE: u32 = 7;
/// Sottotipo del grano in mano: lo riconosce il tutorial dell'isola 3.
const GRAIN: u32 = 12;

/// Grano di una manciata: all'inizio, al secondo tenendo premuto, e al massimo.
const HANDFUL: (f32, f32, f32) = (60.0, 150.0, 400.0);
/// Legno di un albero a grandezza naturale.
const TREE_WOOD: f32 = 400.0;
/// Minerale di una roccia mineraria a grandezza naturale.
const ROCK_ORE: f32 = 500.0;
/// Quanto porta al Magazzino chi lavora, a ogni viaggio, e quanti secondi ci mette.
const LOAD: f32 = 25.0;
const SHIFT: f32 = 10.0;
/// Fin dove una cosa lasciata cadere finisce nel Magazzino.
const PIT: f32 = 9.0;
/// Fin dove una spiga o un albero sono a portata.
const FURROW: f32 = 3.5;
const TRUNK: f32 = 5.0;

/// Fin dove si lavora attorno a un giacimento.
const MINE: f32 = 14.0;
const RIM: f32 = 6.0;

/// Fin dove si vede chi è dell'altro sesso.
const COUPLE: f32 = 3.5;
/// Secondi fra una nascita e l'altra di chi procrea.
const COURTSHIP: f32 = 20.0;
/// Secondi dalla nascita all'età adulta. Secondo `GameBalanceVillager.txt` si nasce a 1 anno e si è
/// adulti a 18; quanto dura un anno non si sa: 10 secondi sono scelti a occhio.
const CHILDHOOD: f32 = 170.0;

/// A che punto è un Discepolo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Labour {
    Going,
    /// Lavora fino a quell'istante.
    Working(f32),
    /// Va a prendere materiali al Magazzino.
    Fetching,
    /// Porta a destinazione quella risorsa, in quella quantità.
    Carrying(u32, f32),
}

/// Ciò che chi lavora cerca di continuo, trovato una volta per ogni istante di lavoro.
#[derive(Debug, Clone)]
pub(crate) struct Shift {
    pub sites: Vec<u32>,
    /// Cantiere e sua catasta.
    pub piles: Vec<(u32, u32)>,
    /// Numero della città e suo Magazzino.
    pub stores: Vec<(u32, u32)>,
}

/// Il mestiere e il posto in cui è stato assegnato.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Trade {
    pub kind: u32,
    pub place: Vec3,
    pub labour: Option<Labour>,
}

pub(crate) fn flat(a: Vec3, b: Vec3) -> f32 {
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

    /// Quanti abitanti di chi gioca fanno ogni mestiere, da 0 (nessuno) a 5.
    pub fn workforce(&self) -> [usize; 6] {
        let mut all = [0; 6];
        let adult = |t: &&Thing| t.kind == thing::VILLAGER && !t.is_dead() && t.platoon.is_none();
        let ours = self.things.values().filter(adult);
        for t in ours.filter(|t| self.ours(t.town)) {
            let kind = t.trade.as_ref().map_or(0, |j| j.kind as usize);
            all[if kind < 6 { kind } else { 0 }] += 1;
        }
        all
    }

    /// Adulti di chi gioca che non fanno niente, a disposizione della mano: chi è dentro un
    /// edificio non si riesce a prendere.
    pub fn idle_hands(&self) -> impl Iterator<Item = (u32, &Thing)> {
        const INSIDE: f32 = 5.0;
        let known = self.things.values().filter(|t| t.building.is_some());
        let wild = self.fixtures.iter().filter(|f| f.building.is_some());
        let roofs = known.map(|t| t.position).chain(wild.map(|f| f.position));
        let roofs: Vec<Vec3> = roofs.collect();
        let all = self.things.iter().map(|(&id, t)| (id, t));
        all.filter(move |(_, t)| {
            t.kind == thing::VILLAGER
                && t.trade.is_none()
                && t.platoon.is_none()
                && !(t.scripted || t.carried || t.limbo || t.is_dead())
                && self.ours(t.town)
                && !roofs.iter().any(|&r| flat(r, t.position) < INSIDE)
        })
    }

    /// Adulto più vicino che non faccia già un certo mestiere.
    pub(crate) fn adult_near(&self, at: Vec3, reach: f32, busy: u32) -> Option<u32> {
        let free = self.things.iter().filter(|(_, t)| {
            t.kind == thing::VILLAGER
                && !t.limbo
                && !t.carried
                && !t.is_dead()
                && t.platoon.is_none()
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
            return self.trade_at(self.hand.position, id).unwrap_or(0);
        }
        let trade = self.things.get(&id).and_then(|t| t.trade.as_ref());
        trade.map_or(0, |t| if t.kind == HELPER { 0 } else { t.kind })
    }

    fn trade_at(&self, at: Vec3, who: u32) -> Option<u32> {
        if self.site_near(at).is_some() {
            return Some(BUILDER);
        }
        if self.in_field(at) {
            return Some(FARMER);
        }
        // Fra un albero e una roccia conta quello più vicino.
        let far = |p: Option<Vec3>| p.map(|p| flat(p, at));
        let tree = far(self.tree_near(at, TRUNK));
        let rock = far(self.ore_near(at, TRUNK));
        if tree.is_some_and(|t| rock.is_none_or(|r| t <= r)) {
            return Some(FORESTER);
        }
        if rock.is_some() || self.lode_near(at, MINE).is_some() {
            return Some(MINER);
        }
        self.partner(at, who, COUPLE).map(|_| BREEDER)
    }

    /// Adulto dell'altro sesso più vicino a un punto, della stessa città.
    fn partner(&self, at: Vec3, who: u32, reach: f32) -> Option<u32> {
        let one = self.things.get(&who)?;
        let town = one.town?;
        let others = self.things.iter().filter(|(&id, t)| {
            id != who
                && t.kind == thing::VILLAGER
                && t.town == Some(town)
                && !(t.limbo || t.carried || t.is_dead())
                && t.platoon.is_none()
                && t.is_male() != one.is_male()
        });
        others
            .map(|(&id, t)| (flat(t.position, at), id))
            .filter(|(d, _)| *d < reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// Un passo di chi procrea: raggiunge qualcuno, si baciano e nasce un bambino.
    fn court(&mut self, id: u32, trade: &Trade, town: Option<u32>) -> Option<Labour> {
        let here = self.things.get(&id)?.position;
        match trade.labour {
            Some(Labour::Working(end)) if self.clock < end => trade.labour,
            Some(Labour::Working(_)) => {
                self.birth(here, town);
                if let Some(t) = self.things.get_mut(&id) {
                    t.act = None;
                }
                None
            }
            Some(Labour::Going) => {
                let other = self.partner(here, id, COUPLE)?;
                let place = self.things[&other].position;
                let male = self.things[&id].is_male();
                for (one, to, man) in [(id, place, male), (other, here, !male)] {
                    let Some(t) = self.things.get_mut(&one) else {
                        continue;
                    };
                    // Chi lavora non si interrompe.
                    if one == other && (t.busy() || t.trade.is_some() || t.scripted) {
                        continue;
                    }
                    t.face(to);
                    let clip = if man { "man" } else { "woman" };
                    t.act = Some(crate::Act {
                        clip: format!("a_p_couple_kiss_{clip}"),
                        time: 0.0,
                        loops: 1.0,
                    });
                }
                Some(Labour::Working(self.clock + COURTSHIP))
            }
            _ => {
                let other = self.partner(trade.place, id, f32::MAX)?;
                let to = self.things[&other].position;
                let away = flat(here, to).max(0.1);
                let to = std::array::from_fn(|i| to[i] + (here[i] - to[i]) / away * 0.8);
                self.send(id, to);
                Some(Labour::Going)
            }
        }
    }

    /// Nasce un bambino, se nelle case c'è posto.
    fn birth(&mut self, at: Vec3, town: Option<u32>) {
        let lives = |t: &&Thing| t.is_person() && t.town == town && !t.is_dead();
        let most = town.and_then(|n| self.crowds.get(&n)).copied();
        let room = self.beds(town).min(most.unwrap_or(usize::MAX));
        if self.things.values().filter(lives).count() >= room {
            return;
        }
        let near = self.things.values().filter(lives);
        // Il popolo è quello dei genitori: sette mestieri ciascuno, il primo è femminile.
        let tribe = near
            .filter(|t| t.kind == thing::VILLAGER && t.sub_kind < 35)
            .min_by(|a, b| flat(a.position, at).total_cmp(&flat(b.position, at)))
            .map_or(21, |t| t.sub_kind / 7 * 7);
        let sub = tribe + if self.random(0.0, 1.0) < 1.0 { 0 } else { 3 };
        let mut child = Thing::new(thing::CHILD, sub, [at[0] + 1.0, at[1], at[2] + 1.0]);
        (child.town, child.born) = (town, Some(self.clock));
        let id = self.new_id().bits;
        self.things.insert(id, child);
    }

    /// Chi è nato in una città diventa adulto. Gli altri bambini li ha messi uno script, che
    /// potrebbe contare sulla loro età.
    fn grow_up(&mut self) {
        let now = self.clock;
        for t in self.things.values_mut() {
            let ripe = t.born.is_some_and(|b| now - b >= CHILDHOOD);
            if ripe && !(t.carried || t.scripted || t.is_dead()) {
                (t.kind, t.born) = (thing::VILLAGER, None);
            }
        }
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
        self.standing_near(thing::TREE, at, reach)
    }

    /// Una roccia mineraria ancora al suo posto.
    fn ore_near(&self, at: Vec3, reach: f32) -> Option<Vec3> {
        self.standing_near(thing::ORE_ROCK, at, reach)
    }

    /// Giacimento non esaurito attorno a un punto.
    fn lode_near(&self, at: Vec3, reach: f32) -> Option<usize> {
        let far = |p: [f32; 2]| (p[0] - at[0]).hypot(p[1] - at[2]);
        let lodes = self.lodes.iter().enumerate();
        lodes
            .filter(|(_, (_, ore))| ore.is_none_or(|o| o > 0.0))
            .map(|(i, (p, _))| (far(*p), i))
            .filter(|(d, _)| *d < reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i)| i)
    }

    /// Un carico di minerale: dal giacimento finché ce n'è, altrimenti da una roccia.
    fn dig(&mut self, at: Vec3) -> f32 {
        if let Some(i) = self.lode_near(at, MINE + TRUNK) {
            return self.lodes[i].1.as_mut().map_or(LOAD, |left| {
                let load = left.min(LOAD);
                *left -= load;
                load
            });
        }
        // Le rocce attorno a un giacimento esaurito non danno altro.
        let near = |p: [f32; 2]| (p[0] - at[0]).hypot(p[1] - at[2]) < MINE + TRUNK;
        let spent = self.lodes.iter().any(|l| near(l.0));
        match self.ore_near(at, TRUNK) {
            Some(_) if !spent => LOAD,
            _ => 0.0,
        }
    }

    fn standing_near(&self, kind: u32, at: Vec3, reach: f32) -> Option<Vec3> {
        let standing = |t: &&Thing| t.kind == kind && !t.carried && !t.falling();
        let grown = self.things.values().filter(standing).map(|t| t.position);
        let wild = self.fixtures.iter().filter(|f| f.kind == kind);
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

    /// Le scorte di una città stanno nel suo Magazzino. Finché non ne ha uno le tiene al Centro, come
    /// all'inizio dell'isola 4, e poi ce le porta.
    pub(crate) fn larder(&mut self, id: u32) -> u32 {
        let town = self.things.get(&id).is_some_and(|t| t.kind == thing::TOWN);
        let storage = town.then(|| self.building(STORAGE, id, 1.0)).flatten();
        let Some(storage) = storage else {
            return id;
        };
        let kept = self
            .things
            .get_mut(&id)
            .map(|t| std::mem::take(&mut t.stock));
        if let Some(s) = self.things.get_mut(&storage) {
            for (resource, amount) in kept.into_iter().flatten() {
                s.store(resource, amount);
            }
        }
        storage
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

    /// Un albero o una roccia mineraria dell'isola presi dalla mano: da ora anche gli script li
    /// vedono.
    pub fn uprooted(&mut self, (model, [x, y, z, scale, ..]): &Placed) -> u32 {
        let ore = model.starts_with("m_orerock");
        let kind = if ore { thing::ORE_ROCK } else { thing::TREE };
        let mut tree = Thing::new(kind, 0, [*x, *y, *z]);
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
        // Una pianta non cade di mano: si posa con un altro clic.
        if self.hand.plan.is_some() {
            return;
        }
        let Some(id) = self.hand.held.take() else {
            return;
        };
        let at = self.hand.position;
        let Some(t) = self.things.get(&id) else {
            return;
        };
        let load = match t.kind {
            thing::TREE => (WOOD, TREE_WOOD * t.scale()),
            thing::ORE_ROCK => (ORE, ROCK_ORE * t.scale()),
            thing::FLAG => {
                self.plant_flag(id, at);
                return;
            }
            _ if t.is_grain() => (FOOD, t.stored(FOOD)),
            // Un soldato torna da solo in fila.
            thing::VILLAGER if t.platoon.is_some() => return,
            thing::VILLAGER if !t.is_dead() => {
                let kind = self.trade_at(at, id);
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
        let site = self.site_near(at).filter(|_| load.0 != FOOD);
        if let Some(site) = site {
            self.stack(site, load.0, load.1);
            self.remove(id);
        } else if let Some(storage) = self.storage_near(at) {
            if let Some(s) = self.things.get_mut(&storage) {
                s.store(load.0, load.1);
            }
            self.remove(id);
        }
    }

    /// I Discepoli che nessuno script comanda vanno al lavoro e portano ciò che raccolgono.
    pub(crate) fn toil(&mut self) {
        self.grow_up();
        let idle = |t: &Thing| {
            t.trade.is_some() && !t.scripted && !t.carried && !t.is_dead() && t.walk.is_none()
        };
        let workers: Vec<u32> = self
            .things
            .iter()
            .filter(|(_, t)| idle(t))
            .map(|(&id, _)| id)
            .collect();
        // Cantieri, cataste e Magazzini si cercano una volta sola per tutti.
        let ids = |test: fn(&Thing) -> bool| self.things.iter().filter(move |(_, t)| test(t));
        self.shift = Some(Shift {
            sites: ids(Thing::is_site).map(|(&id, _)| id).collect(),
            piles: ids(|t| t.serves.is_some())
                .filter_map(|(&id, t)| Some((t.serves?, id)))
                .collect(),
            stores: Vec::new(),
        });
        for id in workers {
            self.labour(id);
        }
        self.shift = None;
    }

    fn labour(&mut self, id: u32) {
        let Some(t) = self.things.get(&id) else {
            return;
        };
        let (Some(trade), here, town) = (t.trade.clone(), t.position, t.town) else {
            return;
        };
        let (clip, tool, load) = match trade.kind {
            BREEDER => {
                let next = self.court(id, &trade, town);
                self.set_labour(id, next);
                return;
            }
            BUILDER | HELPER => {
                let next = self.build(id, &trade, town);
                self.set_labour(id, next);
                return;
            }
            FARMER => ("a_p_farmer_harvesting", "m_genericscythe", FOOD),
            MINER => ("a_p_sledgehammer", "m_generichammer", ORE),
            _ => ("a_p_chopping_tree", "m_genericaxe", WOOD),
        };
        let next = match trade.labour {
            None => {
                let mut to = trade.place;
                if trade.kind == FARMER {
                    to[0] += self.random(-4.0, 4.0);
                    to[2] += self.random(-4.0, 4.0);
                } else if trade.kind == MINER {
                    // Attorno al buco, ognuno da una parte.
                    let hole = self.lode_near(to, MINE).map(|i| self.lodes[i].0);
                    if let Some([x, z]) = hole {
                        let angle = self.random(0.0, std::f32::consts::TAU);
                        to = self.on_ground([x + angle.cos() * RIM, to[1], z + angle.sin() * RIM]);
                    }
                } else if let Some(tree) = self.tree_near(to, 60.0) {
                    // Accanto al tronco, non dentro.
                    let away = flat(here, tree).max(0.1);
                    to = std::array::from_fn(|i| tree[i] + (here[i] - tree[i]) / away * 1.2);
                }
                self.send(id, to);
                Labour::Going
            }
            Some(Labour::Going) => {
                self.perform(id, clip, tool);
                Labour::Working(self.clock + SHIFT)
            }
            Some(Labour::Working(end)) if self.clock < end => return,
            Some(Labour::Working(_)) => {
                let load = if trade.kind == MINER {
                    (ORE, self.dig(here))
                } else {
                    (load, LOAD)
                };
                if load.1 <= 0.0 {
                    // Non c'è più niente da scavare: si torna semplici cittadini.
                    if let Some(t) = self.things.get_mut(&id) {
                        (t.trade, t.tool, t.act) = (None, None, None);
                    }
                    return;
                }
                let storage = self.storage_of(town).and_then(|s| self.things.get(&s));
                let Some(to) = storage.map(|s| s.door.unwrap_or(s.position)) else {
                    return;
                };
                self.send(id, to);
                Labour::Carrying(load.0, load.1)
            }
            Some(Labour::Fetching) => return,
            Some(Labour::Carrying(load, amount)) => {
                let storage = self.storage_of(town);
                if let Some(s) = storage.and_then(|s| self.things.get_mut(&s)) {
                    s.store(load, amount);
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

    pub(crate) fn storage_of(&mut self, town: Option<u32>) -> Option<u32> {
        let number = town?;
        let known = self.shift.as_ref().map(|s| s.stores.iter());
        let known = known.and_then(|mut s| s.find(|(n, _)| *n == number));
        if let Some(&(_, id)) = known.filter(|(_, id)| self.things.contains_key(id)) {
            return Some(id);
        }
        let town = self.town(number)?;
        let store = self.larder(town);
        if let Some(shift) = self.shift.as_mut().filter(|_| store != town) {
            shift.stores.push((number, store));
        }
        Some(store)
    }
}

impl Thing {
    /// Vero per gli uomini; dei personaggi con un nome non si sa.
    pub fn is_male(&self) -> bool {
        self.sub_kind >= 35 || self.sub_kind % 7 != 0
    }

    pub(crate) fn is_disciple(&self) -> bool {
        self.trade.as_ref().is_some_and(|j| j.kind != HELPER)
    }

    fn is_grain(&self) -> bool {
        self.kind == thing::MOBILE && self.sub_kind == GRAIN && self.stored(FOOD) > 0.0
    }
}
