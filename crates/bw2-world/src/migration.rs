//! La maestosità delle città e la gente che, attirata, si trasferisce in quella di chi gioca.
//!
//! La formula è un'ipotesi: `GameBalanceBuilding.txt` dà un valore a ogni edificio, e la riga
//! `Impressiveness` di `GameBalanceResourceGeneral.txt` comincia con 0,9 e 200. Qui 200 moltiplica
//! il valore e 0,9 è quanto conta ogni edificio uguale in più: così le soglie degli script, da
//! 5.000 a 9.000, chiedono una città grande e varia.

use crate::{thing, town::flat, Thing, Vec3, World};
use std::collections::{HashMap, HashSet};

const POINTS: f32 = 200.0;
const REPEAT: f32 = 0.9;
/// Tipo del Centro città fra gli edifici.
const CENTRE: u32 = 12;
/// Quanto prima del confine si fermano gli emigranti, e il passo con cui lo si cerca.
const RESPECT: f32 = 10.0;
const STRIDE: f32 = 4.0;
/// Quanto può restare indietro chi segue la bandiera.
const STRAGGLE: f32 = 12.0;
/// Ogni quanti secondi una città pensa se partire.
const THOUGHT: f32 = 5.0;

/// L'asta e i due teli: in viaggio e in attesa.
const BANNERS: [&str; 2] = [
    "m_bannergeneric+t_flag_migrate",
    "m_bannergeneric+t_flag_migrate_wait",
];

/// Stati di una città per gli script: con gli abitanti in attesa al confine, appena accolti e
/// infine trasferiti, quando la città conta come presa. Durante il viaggio non se ne conosce uno.
const WAITING: u32 = 2;
/// Presa con la forza: chiude l'isola 4 come un trasferimento riuscito.
const STORMED: u32 = 5;
const WELCOMED: u32 = 3;
const MOVED: u32 = 1;
/// Secondi in cui una città risulta appena accolta.
const WELCOME: f32 = 30.0;

#[derive(Debug, Clone)]
struct Migration {
    flag: u32,
    from: u32,
    to: u32,
    goal: Vec3,
    people: Vec<u32>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Migrations {
    under_way: Vec<Migration>,
    /// Città rimaste vuote perché tutti si sono trasferiti, e da quando.
    pub(crate) moved: HashMap<u32, f32>,
    /// Quando la gente di una città è partita e quando è arrivata al confine.
    pub(crate) started: HashMap<u32, f32>,
    pub(crate) arrived: HashMap<u32, f32>,
    /// Quante volte una città ha accolto la gente di un'altra.
    pub(crate) welcomed: HashMap<u32, u32>,
    /// Permessi dati a due città precise: valgono più di quello generale.
    pub(crate) allowed: HashMap<(u32, u32), bool>,
    /// Di quanto la seconda città deve essere più maestosa della prima.
    pub thresholds: HashMap<(u32, u32), f32>,
    /// Città che possono decidere da sole di partire.
    pub free: HashSet<u32>,
    /// Decidono solo gli script.
    pub scripted: bool,
}

/// Posto di ciascuno attorno alla bandiera.
fn slot([x, y, z]: Vec3, i: usize) -> Vec3 {
    let turn = i as f32 * 2.4;
    let far = 2.0 + (i as f32).sqrt() * 1.2;
    [x + turn.cos() * far, y, z + turn.sin() * far]
}

impl World {
    pub(crate) fn number(&self, town: u32) -> Option<u32> {
        let t = self.things.get(&town).filter(|t| t.kind == thing::TOWN);
        t.and_then(|t| t.town)
    }

    pub(crate) fn impressiveness(&self, town: u32) -> f32 {
        let town = Some(town);
        let mine = |t: &&Thing| t.town == town && t.kind == thing::ABODE && !t.is_site();
        let known = self.things.values().filter(mine).filter_map(|t| t.building);
        let wild = self.fixtures.iter();
        let wild = wild.filter(|f| f.town == town && f.kind == thing::ABODE && f.built >= 1.0);
        let mut kinds = HashMap::from([(CENTRE, 1)]);
        for kind in known.chain(wild.filter_map(|f| f.building)) {
            *kinds.entry(kind).or_insert(0) += 1;
        }
        let worth = |(kind, n): (u32, i32)| {
            let base = self.costs.get(&kind).map_or(0.0, |c| c[2]);
            base * POINTS * (1.0 - REPEAT.powi(n)) / (1.0 - REPEAT)
        };
        kinds.into_iter().map(worth).sum()
    }

    pub(crate) fn town_status(&self, town: u32) -> u32 {
        let waits = |m: &Migration| {
            let there = |id: &&u32| {
                let t = self.things.get(id);
                t.is_some_and(|t| flat(t.position, m.goal) < STRAGGLE)
            };
            let arrived = m.people.iter().filter(there).count();
            arrived * 2 > m.people.len()
        };
        if let Some(since) = self.migrations.moved.get(&town) {
            return if self.clock - since < WELCOME {
                WELCOMED
            } else {
                MOVED
            };
        }
        let mut all = self.migrations.under_way.iter();
        match all.find(|m| m.from == town) {
            Some(m) if waits(m) => WAITING,
            _ if self.army.stormed.contains(&town) => STORMED,
            _ => 0,
        }
    }

    /// Bandiera degli emigranti da una città all'altra.
    pub(crate) fn migration(&self, from: u32, to: u32) -> Option<u32> {
        let mut all = self.migrations.under_way.iter();
        all.find(|m| (m.from, m.to) == (from, to)).map(|m| m.flag)
    }

    fn centre_of(&self, town: u32) -> Option<Vec3> {
        let known = self.things.values();
        let mut known = known.filter(|t| t.kind == thing::TOWN && t.town == Some(town));
        let mut wild = self.fixtures.iter();
        let wild = wild.find(|f| f.kind == thing::TOWN && f.town == Some(town));
        known
            .next()
            .map(|t| t.position)
            .or(wild.map(|f| f.position))
    }

    /// Bandiera di chi sta lasciando una città.
    pub(crate) fn leaving(&self, from: u32) -> Option<u32> {
        let mut all = self.migrations.under_way.iter();
        all.find(|m| m.from == from).map(|m| m.flag)
    }

    /// Città verso cui si trasferiscono gli abitanti di un'altra.
    pub(crate) fn destination(&self, from: u32) -> Option<u32> {
        let mut all = self.migrations.under_way.iter();
        let there = self.migrations.moved.contains_key(&from);
        let to = all.find(|m| m.from == from).map(|m| m.to);
        to.or(self.player_town.filter(|_| there))
    }

    /// Città verso cui va chi segue questa bandiera.
    pub(crate) fn migrating_to(&self, flag: u32) -> Option<u32> {
        let mut all = self.migrations.under_way.iter();
        all.find(|m| m.flag == flag).map(|m| m.to)
    }

    /// Città di un giocatore.
    pub(crate) fn towns_of(&self, side: u32) -> std::collections::BTreeSet<u32> {
        let known = self.things.values().filter(|t| t.kind == thing::TOWN);
        let wild = self.fixtures.iter().filter(|f| f.kind == thing::TOWN);
        known
            .filter_map(|t| t.town)
            .chain(wild.filter_map(|f| f.town))
            .filter(|&n| self.side(Some(n)) == side)
            .collect()
    }

    pub(crate) fn on_ground(&self, [x, y, z]: Vec3) -> Vec3 {
        [x, self.ground.as_ref().map_or(y, |g| g(x, z)), z]
    }

    /// Tutti gli abitanti si mettono in marcia dietro una bandiera.
    pub(crate) fn emigrate(&mut self, from: u32, to: u32) {
        let gone = self.migrations.moved.contains_key(&from);
        let leaving = self.migrations.under_way.iter().any(|m| m.from == from);
        let (Some(start), Some(end)) = (self.centre_of(from), self.centre_of(to)) else {
            return;
        };
        let people = self.things.iter().filter(|(_, t)| {
            t.is_person()
                && t.town == Some(from)
                && t.platoon.is_none()
                && !(t.is_dead() || t.limbo || t.carried)
        });
        let people: Vec<u32> = people.map(|(&id, _)| id).collect();
        // Chi è già nostro non ha motivo di trasferirsi.
        if gone || leaving || people.is_empty() || self.ours(Some(from)) {
            return;
        }
        // Si fermano prima di entrare nell'influenza di chi li deve accogliere.
        let far = flat(start, end).max(0.1);
        let along = |d: f32| -> Vec3 {
            self.on_ground(std::array::from_fn(|i| {
                start[i] + (end[i] - start[i]) * (d / far).clamp(0.0, 1.0)
            }))
        };
        let steps = (0..).map(|i| i as f32 * STRIDE).take_while(|d| *d < far);
        let border = steps.into_iter().find(|&d| self.influence(along(d)) > 0.0);
        let goal = along(border.unwrap_or(far) - RESPECT);
        let mut flag = Thing::new(thing::FLAG, 0, start);
        flag.mesh = Some(BANNERS[0].into());
        flag.town = Some(from);
        let id = self.new_id().bits;
        self.things.insert(id, flag);
        for (i, &p) in people.iter().enumerate() {
            if let Some(t) = self.things.get_mut(&p) {
                (t.trade, t.tool) = (None, None);
            }
            self.send(p, slot(goal, i));
        }
        self.migrations.started.insert(from, self.clock);
        self.migrations.arrived.remove(&from);
        self.migrations.under_way.push(Migration {
            flag: id,
            from,
            to,
            goal,
            people,
        });
    }

    /// Un momento di viaggio di tutti gli emigranti.
    pub(crate) fn travel(&mut self, dt: f32) {
        let mut under_way = std::mem::take(&mut self.migrations.under_way);
        under_way.retain_mut(|m| {
            m.people
                .retain(|id| self.things.get(id).is_some_and(|t| !t.is_dead()));
            if m.people.is_empty() {
                self.remove(m.flag);
            }
            let held = self.hand.held == Some(m.flag);
            let Some(flag) = self.things.get(&m.flag) else {
                return false;
            };
            let (here, left) = (flag.position, flat(flag.position, m.goal));
            if !(held || flag.carried) && left > 0.5 {
                let part = (thing::WALK_SPEED * dt * self.speed / left).min(1.0);
                let next = std::array::from_fn(|i| here[i] + (m.goal[i] - here[i]) * part);
                let next = self.on_ground(next);
                if let Some(t) = self.things.get_mut(&m.flag) {
                    t.position = next;
                    t.facing = [0, 2].map(|i| (m.goal[i] - here[i]) / left);
                }
            }
            for (i, &id) in m.people.iter().enumerate() {
                let t = &self.things[&id];
                let idle = t.walk.is_none() && !(t.carried || t.scripted || t.busy());
                if idle && flat(t.position, m.goal) > STRAGGLE {
                    self.send(id, slot(m.goal, i));
                }
            }
            true
        });
        for m in &under_way {
            let waits = flat(self.position(m.flag), m.goal) <= 0.5;
            if waits {
                let first = self.migrations.arrived.entry(m.from);
                first.or_insert(self.clock);
            }
            if let Some(t) = self.things.get_mut(&m.flag) {
                if t.mesh.as_deref() != Some(BANNERS[usize::from(waits)]) {
                    t.mesh = Some(BANNERS[usize::from(waits)].into());
                }
            }
        }
        self.migrations.under_way.append(&mut under_way);
        let thought = |t: f32| (t / THOUGHT).floor();
        if thought(self.clock) == thought(self.clock - dt) || self.migrations.scripted {
            return;
        }
        let wishes = self.migrations.thresholds.iter();
        let wishes: Vec<_> = wishes
            .filter(|((from, to), &gap)| {
                let free = self.migrations.free.contains(from);
                *self.migrations.allowed.get(&(*from, *to)).unwrap_or(&free)
                    && self.impressiveness(*to) >= self.impressiveness(*from) + gap
            })
            .map(|(&towns, _)| towns)
            .collect();
        for (from, to) in wishes {
            self.emigrate(from, to);
        }
    }

    /// La mano ha lasciato una bandiera: nell'influenza accoglie la gente, fuori la sposta.
    pub(crate) fn plant_flag(&mut self, flag: u32, at: Vec3) {
        let mut all = self.migrations.under_way.iter();
        let Some(i) = all.position(|m| m.flag == flag) else {
            return;
        };
        if self.influence(at) <= 0.0 {
            self.migrations.under_way[i].goal = self.on_ground(at);
            return;
        }
        let m = self.migrations.under_way.remove(i);
        self.remove(flag);
        self.migrations.moved.insert(m.from, self.clock);
        *self.migrations.welcomed.entry(m.to).or_default() += 1;
        for (i, id) in m.people.into_iter().enumerate() {
            if let Some(t) = self.things.get_mut(&id) {
                t.town = Some(m.to);
            }
            self.send(id, self.on_ground(slot(at, i)));
        }
    }

    /// Rimanda a casa gli emigranti.
    pub(crate) fn turn_away(&mut self, flag: u32) {
        let mut all = self.migrations.under_way.iter();
        let Some(i) = all.position(|m| m.flag == flag) else {
            return;
        };
        let m = self.migrations.under_way.remove(i);
        self.remove(flag);
        if let Some(home) = self.centre_of(m.from) {
            for (i, id) in m.people.into_iter().enumerate() {
                self.send(id, self.on_ground(slot(home, i + 60)));
            }
        }
    }

    /// Fa nascere un abitante scritto nella mappa.
    pub fn settle(&mut self, sub_kind: u32, child: bool, [x, z]: [f32; 2], town: Option<u32>) {
        let at = self.on_ground([x, 0.0, z]);
        let kind = if child { thing::CHILD } else { thing::VILLAGER };
        let mut t = Thing::new(kind, sub_kind, at);
        t.town = town;
        let id = self.new_id().bits;
        self.things.insert(id, t);
    }
}
