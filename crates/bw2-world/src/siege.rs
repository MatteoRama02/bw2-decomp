//! Le catapulte: marciano, caricano e tirano massi contro mura, porte, edifici e soldati.
//!
//! Portata, tempo di carica e dispersione vengono da `GameBalanceArmy.txt`, con le colonne
//! riconosciute dai valori. Danni, costo e resistenza sono scelti a occhio.

use crate::{
    army::Order,
    thing,
    town::{flat, ORE, WOOD},
    walls::Leg,
    Act, Thing, Vec3, World,
};
use bw2_script::vm::Value;
use std::collections::VecDeque;

const MODEL: &str = "s_greek_catapult";
const BANNER: &str = "m_bannergeneric";
/// Passo di marcia, in unità al turno.
const PACE: f32 = 0.2;
/// Velocità di un masso, da che altezza parte e secondi dall'inizio del tiro.
const ROCK: f32 = 45.0;
const ARM: f32 = 5.0;
const SWING: f32 = 0.5;
/// Raggio in cui il masso ferisce le persone, e quello in cui danneggia muri ed edifici.
const CRUSH: f32 = 4.0;
const SMASH: f32 = 8.0;
/// Salute tolta a una persona, e colpi per abbattere un edificio.
const WOUND: f32 = 0.8;
const SHOTS: f32 = 6.0;
/// Più vicino di così non sa tirare sui soldati: è il 30 della tabella, che sembra questo.
const NEAREST: f32 = 30.0;
/// Quanto dentro la portata si va a mettere, per non restare al limite.
const CLOSE: f32 = 0.9;
/// Da quanto vicino i soldati la fanno a pezzi, e secondi che ci mette uno solo.
const REACH: f32 = 4.0;
pub(crate) const STURDY: f32 = 200.0;
/// Secondi per cadere a pezzi.
const RUIN: f32 = 3.3;
/// Prezzo per chi gioca: legno e minerale.
const PRICE: [f32; 2] = [500.0, 500.0];
/// Edifici che non si abbattono: il Centro città e le porte, che seguono le mura.
const SPARED: [u32; 2] = [12, 33];

/// Una riga della tabella, per livello.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Catapult {
    pub range: f32,
    pub reload: f32,
    /// Di quanto può sbagliare.
    pub scatter: f32,
}

const PLAIN: Catapult = Catapult {
    range: 100.0,
    reload: 7.0,
    scatter: 4.0,
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Task {
    Go(Vec3),
    /// Un tiro su un punto.
    Shell(Vec3),
    /// Tiri su una cosa finché esiste; di una città, sui suoi edifici.
    Raze(u32),
}

#[derive(Debug, Clone)]
struct Engine {
    id: u32,
    flag: u32,
    level: usize,
    /// Azione chiesta dagli script, con l'oggetto o il posto.
    orders: VecDeque<(u32, Task)>,
    legs: VecDeque<Leg>,
    /// Dove sta andando.
    bound: Option<Vec3>,
    ready: f32,
    loaded: bool,
    /// Tira da sola su chi le si avvicina.
    auto: bool,
    /// Quando è stata distrutta.
    ruined: Option<f32>,
}

#[derive(Debug, Clone)]
struct Rock {
    from: Vec3,
    to: Vec3,
    since: f32,
    side: u32,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Siege {
    engines: Vec<Engine>,
    rocks: Vec<Rock>,
    /// Livello delle nuove catapulte di chi gioca.
    pub start: u32,
}

impl World {
    /// Mette in campo una catapulta di una città.
    pub(crate) fn create_engine(&mut self, level: u32, town: Option<u32>, at: Vec3) -> Value {
        let at = self.on_ground(at);
        let mut t = Thing::new(thing::ENGINE, level, at);
        (t.mesh, t.town, t.fixed) = (Some(MODEL.into()), town, true);
        t.set_property(thing::SPEED, Value::float(PACE), None);
        let id = self.new_id();
        self.things.insert(id.bits, t);
        let flag = self.raise_flag(at, town, BANNER);
        self.siege.engines.push(Engine {
            id: id.bits,
            flag,
            level: level as usize,
            orders: VecDeque::new(),
            legs: VecDeque::new(),
            bound: None,
            ready: 0.0,
            loaded: true,
            auto: true,
            ruined: None,
        });
        id
    }

    /// Schiera una catapulta di chi gioca, per cominciare da metà partita.
    pub fn park(&mut self, [x, z]: [f32; 2]) {
        self.create_engine(0, self.player_town, [x, 0.0, z]);
    }

    /// Una città comandata dagli script ne costruisce una, senza spendere niente.
    pub(crate) fn draft_engine(&mut self, level: u32, town: u32) -> Option<Value> {
        const DOOR: Vec3 = [8.0, 0.0, 14.0];
        let works = |t: &&Thing| t.building == Some(WORKSHOP) && t.town == Some(town);
        let built = self.things.values().find(works).map(|t| t.position);
        let wild = self.fixtures.iter();
        let wild = wild.filter(|f| f.building == Some(WORKSHOP) && f.town == Some(town));
        let place = built.or(wild.map(|f| f.position).next());
        let place = place.or_else(|| self.centre(town))?;
        let at = std::array::from_fn(|i| place[i] + DOOR[i]);
        Some(self.create_engine(level, Some(town), at))
    }

    /// Chi gioca posa la bandiera dell'Officina: la catapulta si paga e va in quel punto.
    pub(crate) fn buy_engine(&mut self, workshop: u32, at: Vec3) {
        let Some(town) = self.things.get(&workshop).and_then(|t| t.town) else {
            return;
        };
        let Some(storage) = self.storage_of(Some(town)) else {
            return;
        };
        let price = [(WOOD, PRICE[0]), (ORE, PRICE[1])];
        let Some(s) = self.things.get_mut(&storage) else {
            return;
        };
        if price.iter().any(|&(r, cost)| s.stored(r) < cost) {
            return;
        }
        for (r, cost) in price {
            s.store(r, -cost);
        }
        let door = self.things[&workshop].place([0.0, 0.0, 14.0]);
        let id = self.create_engine(self.siege.start, Some(town), door).bits;
        self.aim(id, 1, Some(Task::Go(at)));
    }

    /// Le catapulte che sono ancora intere.
    fn engines(&self) -> impl Iterator<Item = &Engine> {
        self.siege.engines.iter().filter(|e| e.ruined.is_none())
    }

    /// Le catapulte che si possono affrontare, con la loro parte.
    pub(crate) fn engine_posts(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        let all = self.engines().filter(|e| !self.away(e.id));
        all.map(|e| (e.id, self.engine_side(e.id)))
    }

    /// Catapulta nemica più vicina a un punto.
    pub(crate) fn hostile_engine(&self, side: u32, at: Vec3, reach: f32) -> Option<u32> {
        self.engine_posts()
            .filter(|&(_, theirs)| theirs != side)
            .map(|(id, _)| (flat(self.position(id), at), id))
            .filter(|(far, _)| *far <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// Plotone nemico più vicino fra due distanze.
    fn hostile_beyond(&self, side: u32, at: Vec3, least: f32, most: f32) -> Option<u32> {
        let all = self.army.platoons.iter();
        all.filter(|p| self.flock_side(p) != side)
            .map(|p| (flat(self.position(p.id), at), p.id))
            .filter(|(far, _)| (least..=most).contains(far))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    fn engine(&self, id: u32) -> Option<&Engine> {
        self.engines().find(|e| e.id == id)
    }

    /// Catapulta di chi gioca con quella bandiera.
    pub(crate) fn engine_of(&self, flag: u32) -> Option<u32> {
        let e = self.engines().find(|e| e.flag == flag)?;
        (self.engine_side(e.id) == crate::army::PLAYER).then_some(e.id)
    }

    fn engine_side(&self, id: u32) -> u32 {
        let t = self.things.get(&id);
        let given = t.and_then(|t| t.properties.get(&thing::OWNER));
        given.map_or_else(|| self.side(t.and_then(|t| t.town)), |v| v.as_f32() as u32)
    }

    pub(crate) fn is_engine(&self, id: u32) -> bool {
        self.engine(id).is_some()
    }

    pub(crate) fn tasks_of(&self, id: u32) -> Option<usize> {
        self.engine(id).map(|e| e.orders.len())
    }

    /// Aggiunge un ordine, o li toglie tutti.
    pub(crate) fn aim(&mut self, id: u32, action: u32, task: Option<Task>) {
        let Some(e) = self.siege.engines.iter_mut().find(|e| e.id == id) else {
            return;
        };
        match task {
            Some(task) if e.orders.len() < 100 => e.orders.push_back((action, task)),
            Some(_) => {}
            None => {
                e.orders.clear();
                (e.bound, e.legs) = (None, VecDeque::new());
                if let Some(t) = self.things.get_mut(&id) {
                    t.walk = None;
                }
            }
        }
    }

    pub(crate) fn engine_auto(&mut self, id: u32, on: bool) {
        let mut all = self.siege.engines.iter_mut();
        if let Some(e) = all.find(|e| e.id == id) {
            e.auto = on;
        }
    }

    /// Vero se la prima cosa da fare è quell'azione su quell'oggetto, o in quel posto.
    pub(crate) fn engine_acts(&self, id: u32, action: u32, on: Result<u32, Vec3>) -> bool {
        let order = self.engine(id).and_then(|e| e.orders.front());
        order.is_some_and(|(a, task)| {
            *a == action
                && match (task, on) {
                    (Task::Raze(target), Ok(id)) => *target == id,
                    (Task::Go(p) | Task::Shell(p), Err(at)) => flat(*p, at) < 1.0,
                    _ => false,
                }
        })
    }

    pub(crate) fn engine_near(&self, side: u32, at: Vec3, reach: f32) -> Option<u32> {
        self.engines()
            .filter(|e| self.engine_side(e.id) == side)
            .map(|e| (flat(self.position(e.id), at), e.id))
            .filter(|(far, _)| *far <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    pub(crate) fn best_engine(&self, side: u32) -> Option<u32> {
        let all = self.engines().filter(|e| self.engine_side(e.id) == side);
        all.max_by_key(|e| e.level).map(|e| e.id)
    }

    /// Quello che gli script chiamano ordine con una posizione: 1 e 6 ci vanno, 5 e 10 tirano.
    pub(crate) fn task_at(action: u32, at: Vec3) -> Task {
        match action {
            5 | 10 => Task::Shell(at),
            _ => Task::Go(at),
        }
    }

    /// Chi gioca posa la bandiera di una sua catapulta: il bersaglio è ciò che c'è sotto.
    pub(crate) fn point_engine(&mut self, id: u32, at: Vec3) {
        const POINTED: f32 = 9.0;
        let side = self.engine_side(id);
        let foe = self.hostile_near(side, at, POINTED);
        let foe = foe.or_else(|| self.building_at(at, side, POINTED));
        let task = match foe {
            Some(foe) => Task::Raze(foe),
            None => match self.wall_at(at, POINTED) {
                Some(wall) => Task::Raze(wall),
                None => Task::Go(at),
            },
        };
        self.aim(id, 0, None);
        let action = u32::from(matches!(task, Task::Go(_)));
        self.aim(id, action, Some(task));
    }

    /// Massi in volo.
    pub fn rocks(&self) -> impl Iterator<Item = Vec3> + '_ {
        let flying = self.siege.rocks.iter().filter(|r| self.clock >= r.since);
        flying.map(|r| {
            let long = flat(r.from, r.to).max(0.1);
            let part = ((self.clock - r.since) * ROCK / long).min(1.0);
            let mut at: Vec3 = std::array::from_fn(|i| r.from[i] + (r.to[i] - r.from[i]) * part);
            at[1] += long * 1.2 * part * (1.0 - part);
            at
        })
    }

    /// Riassunto per chi prova il gioco: giocatore, posto e ordini in coda.
    pub fn batteries(&self) -> Vec<(u32, Vec3, usize)> {
        let all = self.engines();
        all.map(|e| (self.engine_side(e.id), self.position(e.id), e.orders.len()))
            .collect()
    }

    /// Un momento di assedio.
    pub(crate) fn besiege(&mut self, dt: f32) {
        self.land();
        if self.siege.engines.is_empty() {
            return;
        }
        let mut engines = std::mem::take(&mut self.siege.engines);
        engines.retain_mut(|e| {
            let gone = !self.things.contains_key(&e.id);
            let over = e.ruined.is_some_and(|when| self.clock - when > RUIN);
            if gone || over {
                if self.army.banner == Some(e.flag) {
                    self.army.banner = None;
                }
                self.remove(e.flag);
                self.remove(e.id);
                return false;
            }
            if e.ruined.is_none() && !self.away(e.id) {
                self.assail(e, dt);
                if e.ruined.is_none() {
                    self.operate(e);
                }
            }
            true
        });
        // Nel frattempo nessuno può averne costruite altre.
        self.siege.engines = engines;
    }

    /// I nemici che le arrivano addosso la fanno a pezzi.
    fn assail(&mut self, e: &mut Engine, dt: f32) {
        let (side, here) = (self.engine_side(e.id), self.position(e.id));
        let foes = self.army.platoons.iter();
        let foes = foes.filter(|p| self.flock_side(p) != side && !self.away(p.id));
        let men = foes.flat_map(|p| p.men.iter().filter(|m| !p.unarmed.contains(m)));
        let near = men.filter(|&&m| flat(self.position(m), here) < REACH);
        let harm = near.count() as f32 * dt * self.speed / STURDY;
        let ours = side == crate::army::PLAYER;
        if let Some(t) = self.things.get_mut(&e.flag) {
            t.position = [here[0], here[1] + 5.0, here[2]];
            t.fixed = !ours;
        }
        if harm > 0.0 {
            self.hurt(e.id, harm);
        }
        let Some(t) = self.things.get_mut(&e.id) else {
            return;
        };
        if t.property(thing::HEALTH).as_f32() <= 0.0 {
            e.ruined = Some(self.clock);
            t.walk = None;
            t.act = Some(act("destroyed"));
        }
    }

    fn operate(&mut self, e: &mut Engine) {
        let here = self.position(e.id);
        let stats = self.catapult(e.level);
        let side = self.engine_side(e.id);
        let Some((_, task)) = e.orders.front().cloned() else {
            // Senza ordini tira a chi le capita a tiro.
            let foe = || self.hostile_beyond(side, here, NEAREST, stats.range);
            match e.auto.then(foe).flatten() {
                Some(foe) => drop(self.shoot(e, self.position(foe), stats, side)),
                None => self.wind(e),
            }
            return;
        };
        let target = match task {
            Task::Go(at) => {
                if self.march(e, at, side) {
                    e.orders.pop_front();
                }
                return;
            }
            Task::Shell(at) => Some(at),
            Task::Raze(id) => self.mark(id, here, side),
        };
        let Some(target) = target else {
            e.orders.pop_front();
            return;
        };
        let far = flat(here, target);
        if far > stats.range {
            let keep = stats.range * CLOSE / far;
            let stand = std::array::from_fn(|i| target[i] + (here[i] - target[i]) * keep);
            // Se una porta sbarra la strada, `march` la prende di mira.
            self.march(e, stand, side);
            return;
        }
        let shot = self.shoot(e, target, stats, side);
        if shot && matches!(task, Task::Shell(_)) {
            e.orders.pop_front();
        }
    }

    /// Dove tirare per colpire qualcosa; niente se non esiste più.
    fn mark(&self, id: u32, here: Vec3, side: u32) -> Option<Vec3> {
        let t = self.things.get(&id)?;
        // Una città già presa non si bombarda.
        if t.town.is_some() && self.owner(id) == Some(side as f32) {
            return None;
        }
        if t.kind != thing::TOWN {
            return Some(t.position);
        }
        let town = t.town;
        let known = self.things.values();
        let known = known.filter(|t| t.kind == thing::ABODE && t.town == town && fragile(t));
        let wild = self.fixtures.iter();
        let wild = wild.filter(|f| f.kind == thing::ABODE && f.town == town && f.built >= 1.0);
        let wild = wild.filter(|f| f.building.is_none_or(|b| !SPARED.contains(&b)));
        known
            .map(|t| t.position)
            .chain(wild.map(|f| f.position))
            .min_by(|a, b| flat(*a, here).total_cmp(&flat(*b, here)))
    }

    /// Va verso un posto; vero quando ci è arrivata.
    fn march(&mut self, e: &mut Engine, to: Vec3, side: u32) -> bool {
        let here = self.position(e.id);
        // Chi si apposta contro un bersaglio che si muove corregge la strada ogni tanto.
        if e.bound.is_none_or(|b| flat(b, to) > 10.0) {
            e.legs = self.way(here, to, side).into();
            e.legs.push_back(Leg::To(self.on_ground(to)));
            e.bound = Some(to);
            if let Some(t) = self.things.get_mut(&e.id) {
                t.walk = None;
            }
        }
        match e.legs.front().cloned() {
            Some(Leg::Break(gate)) => match self.shut(gate, side) {
                Some(gate) => drop(self.shoot(e, gate, self.catapult(e.level), side)),
                None => drop(e.legs.pop_front()),
            },
            Some(Leg::To(at)) if flat(here, at) < 1.5 => {
                e.legs.pop_front();
            }
            Some(Leg::To(at)) => {
                if self.things[&e.id].walk.is_none() {
                    self.send(e.id, at);
                }
            }
            None => {
                if let Some(t) = self.things.get_mut(&e.id) {
                    t.walk = None;
                }
                e.bound = None;
                return true;
            }
        }
        false
    }

    /// Dopo un tiro riporta giù il braccio.
    fn wind(&mut self, e: &mut Engine) {
        let Some(t) = self.things.get_mut(&e.id) else {
            return;
        };
        if !e.loaded && !t.busy() {
            e.loaded = true;
            t.act = Some(act("load"));
        }
    }

    /// Tira, se è carica: vero quando il masso parte.
    fn shoot(&mut self, e: &mut Engine, to: Vec3, stats: Catapult, side: u32) -> bool {
        if let Some(t) = self.things.get_mut(&e.id) {
            t.walk = None;
            t.face(to);
        }
        e.bound = None;
        if self.clock < e.ready {
            self.wind(e);
            return false;
        }
        let mut miss = || self.random(-100.0, 100.0) / 100.0 * stats.scatter;
        let (x, z) = (to[0] + miss(), to[2] + miss());
        let to = self.on_ground([x, to[1], z]);
        let [x, y, z] = self.position(e.id);
        if let Some(t) = self.things.get_mut(&e.id) {
            t.act = Some(act("fire"));
        }
        self.siege.rocks.push(Rock {
            from: [x, y + ARM, z],
            to,
            since: self.clock + SWING,
            side,
        });
        (e.ready, e.loaded) = (self.clock + stats.reload, false);
        true
    }

    fn catapult(&self, level: usize) -> Catapult {
        let last = self.catapults.len().saturating_sub(1);
        self.catapults
            .get(level.min(last))
            .copied()
            .unwrap_or(PLAIN)
    }

    /// I massi arrivati a terra.
    fn land(&mut self) {
        let now = self.clock;
        let there = |r: &Rock| (now - r.since) * ROCK >= flat(r.from, r.to);
        let landed: Vec<Rock> = self
            .siege
            .rocks
            .iter()
            .filter(|r| there(r))
            .cloned()
            .collect();
        self.siege.rocks.retain(|r| !there(r));
        for r in landed {
            self.crash(r.to, r.side);
        }
    }

    /// Un masso cade: ne soffrono solo i nemici di chi l'ha tirato.
    fn crash(&mut self, at: Vec3, side: u32) {
        let foes = self.army.platoons.iter();
        let foes = foes.filter(|p| self.flock_side(p) != side && !self.away(p.id));
        let men = foes.flat_map(|p| p.men.iter().copied());
        let hit = men.filter(|&m| flat(self.position(m), at) < CRUSH);
        for man in hit.collect::<Vec<_>>() {
            if self.hurt(man, WOUND) {
                self.fell(man);
            }
        }
        let engines = self.engines().filter(|e| self.engine_side(e.id) != side);
        let hit = engines.filter(|e| flat(self.position(e.id), at) < CRUSH);
        for id in hit.map(|e| e.id).collect::<Vec<_>>() {
            self.hurt(id, WOUND / 2.0);
        }
        self.breach(at, SMASH, side);
        if let Some(id) = self.building_at(at, side, SMASH) {
            self.hurt(id, 1.0 / SHOTS);
            let left = self.things.get(&id);
            if left.is_some_and(|t| t.property(thing::HEALTH).as_f32() <= 0.01) {
                self.remove(id);
            }
        }
    }

    /// Edificio più vicino di un'altra parte che si può abbattere.
    fn building_at(&mut self, at: Vec3, side: u32, reach: f32) -> Option<u32> {
        let foreign = |town: Option<u32>| town.is_some() && self.side(town) != side;
        let known = self.things.iter();
        let known = known
            .filter(|(_, t)| t.kind == thing::ABODE && foreign(t.town) && fragile(t))
            .map(|(&id, t)| (flat(t.position, at), id))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let wild = self.fixtures.iter().enumerate();
        let wild = wild
            .filter(|(_, f)| f.kind == thing::ABODE && foreign(f.town))
            .filter(|(_, f)| f.building.is_none_or(|b| !SPARED.contains(&b)))
            .map(|(i, f)| (flat(f.position, at), i))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let limit = known.map_or(reach, |k| k.0.min(reach));
        if let Some((_, i)) = wild.filter(|w| w.0 < limit) {
            return Some(self.adopt(i));
        }
        known.filter(|k| k.0 < reach).map(|k| k.1)
    }

    /// Un plotone si unisce a un altro.
    pub(crate) fn merge(&mut self, from: u32, into: u32) {
        let find = |w: &World, id| w.army.platoons.iter().position(|p| p.id == id);
        if from == into || find(self, into).is_none() {
            return;
        }
        let Some(i) = find(self, from) else {
            return;
        };
        let gone = self.army.platoons.remove(i);
        for m in &gone.men {
            if let Some(t) = self.things.get_mut(m) {
                t.platoon = Some(into);
            }
        }
        let here = self.position(into);
        if let Some(p) = self.army.platoons.iter_mut().find(|p| p.id == into) {
            p.men.extend(gone.men);
            // Chi si deve ancora armare lo fa alla porta del plotone in cui entra.
            p.unarmed.extend(gone.unarmed);
            p.kills += gone.kills;
            p.marching = None;
            if p.orders.is_empty() {
                p.orders.push_back(Order::Go(here));
            }
        }
        if self.army.banner == Some(gone.flag) {
            self.army.banner = None;
        }
        self.remove(gone.flag);
        self.remove(gone.id);
    }
}

/// Tipo dell'Officina fra gli edifici.
pub(crate) const WORKSHOP: u32 = 17;

fn fragile(t: &Thing) -> bool {
    !(t.safe || t.limbo || t.carried) && t.building.is_none_or(|b| !SPARED.contains(&b))
}

fn act(name: &str) -> Act {
    Act {
        clip: format!("a_greek_catapult_{name}"),
        time: 0.0,
        loops: 1.0,
    }
}
