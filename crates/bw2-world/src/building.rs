//! Le case: piante da trascinare, cantieri, cataste e chi costruisce.
//!
//! I costi vengono da `GameBalanceBuilding.txt`; tempi e distanze sono scelti a occhio.

use crate::{
    thing,
    town::{flat, Labour, Trade, BUILDER, HELPER, WOOD},
    Act, Thing, Vec3, World,
};
use bw2_script::vm::Value;

/// Legno per le case da A a E.
const COST: [f32; 5] = [280.0, 300.0, 320.0, 800.0, 1200.0];
/// Posti nelle stesse case: l'undicesimo numero della tabella, che sembra la capienza.
const BEDS: [usize; 5] = [10, 12, 14, 24, 35];
/// Chi trova posto anche senza case.
const CAMP: usize = 40;
/// Legno che un costruttore mette in opera in un turno, e quanto dura il turno.
const PIECE: f32 = 40.0;
/// Legno portato a ogni viaggio dal Magazzino.
const ARMFUL: f32 = 80.0;
const TURN: f32 = 8.0;
/// Legno al secondo quando costruisce la mano.
const DIVINE: f32 = 60.0;
/// Cittadini che vanno a dare una mano a un cantiere.
const HELPERS: usize = 3;
/// Mestiere di chi costruisce, nella numerazione di `SET_TOWN_JOB_AVAILABILITY`.
const BUILDER_JOB: u32 = 12;
/// Fin dove si è su una casa e sul Centro città.
const HOUSE: f32 = 6.5;
const CENTRE: f32 = 8.0;
/// Raggio dell'influenza del Centro città e di ogni altro edificio.
const INFLUENCE: (f32, f32) = (100.0, 40.0);
/// Quanto va trascinata la mano per staccare una pianta.
const PULL: f32 = 1.5;
/// Dislivello massimo sotto una casa.
const SLOPE: f32 = 3.0;
/// Cambi di verso, ravvicinati, che svuotano la mano.
const SHAKES: u32 = 4;

/// Una pianta che si sta staccando.
#[derive(Debug, Clone)]
pub(crate) struct Pull {
    kind: u32,
    from: Vec3,
}

/// Lo scuotere la mano a destra e a sinistra.
#[derive(Debug, Clone, Default)]
pub(crate) struct Shake {
    at: Vec3,
    way: [f32; 2],
    run: f32,
    turns: u32,
    last: f32,
}

impl Shake {
    fn follow(&mut self, to: Vec3, now: f32) -> bool {
        let step = [to[0] - self.at[0], to[2] - self.at[2]];
        self.at = to;
        let length = step[0].hypot(step[1]);
        if length > 1e-3 {
            if step[0] * self.way[0] + step[1] * self.way[1] < 0.0 {
                let close = now - self.last < 0.5 && self.run > 1.0;
                self.turns = if close { self.turns + 1 } else { 0 };
                (self.last, self.run) = (now, 0.0);
            }
            self.way = step;
            self.run += length;
        }
        self.turns >= SHAKES
    }
}

fn house(kind: Option<u32>) -> Option<u32> {
    kind.filter(|&k| (k as usize) < COST.len())
}

impl World {
    /// Il numero della città di chi gioca e la sua posizione.
    fn capital(&self) -> Option<(u32, Vec3)> {
        let number = self.player_town?;
        let same = |kind, town| kind == thing::TOWN && town == Some(number);
        let known = self.things.values().find(|t| same(t.kind, t.town));
        let wild = || self.fixtures.iter().find(|f| same(f.kind, f.town));
        let at = known
            .map(|t| t.position)
            .or_else(|| wild().map(|f| f.position))?;
        Some((number, at))
    }

    /// Influenza di chi gioca in un punto: 1 dentro il cerchio della sua città, 0 fuori.
    pub(crate) fn influence(&self, at: Vec3) -> f32 {
        let Some((number, centre)) = self.capital() else {
            return 0.0;
        };
        let near = |town: Option<u32>, built: f32, p: Vec3| {
            town == Some(number) && built >= 1.0 && flat(p, at) < INFLUENCE.1
        };
        let mut known = self.things.values().filter(|t| t.kind == thing::ABODE);
        let mut wild = self.fixtures.iter().filter(|f| f.kind == thing::ABODE);
        let inside = flat(centre, at) < INFLUENCE.0
            || known.any(|t| near(t.town, t.property(thing::BUILT).as_f32(), t.position))
            || wild.any(|f| near(f.town, f.built, f.position));
        f32::from(u8::from(inside))
    }

    /// Nome del modello di una casa, nello stile del Centro città.
    fn house_model(&self, kind: u32) -> String {
        let letter = char::from(b'a' + kind as u8);
        // Chi gioca è sempre a capo dei Greci.
        format!("m_greekabode_{letter}")
    }

    /// Pianta in mostra sul Centro città, quando si può prendere: modello e posizione.
    pub fn blueprint(&self) -> Option<(String, Vec3)> {
        // Altezza del punto `bws_ep_tc_buildings` del modello.
        const TOP: f32 = 3.63;
        let kind = house(self.menu)?;
        let [x, y, z] = self.capital()?.1;
        Some((self.house_model(kind), [x, y + TOP, z]))
    }

    /// Che pianta si stacca da qui: quella del Centro città o quella di una casa finita.
    fn source(&self, at: Vec3) -> Option<u32> {
        let (number, centre) = self.capital()?;
        self.menu?;
        if flat(centre, at) < CENTRE {
            return house(self.menu);
        }
        let known = self.things.values();
        let known = known
            .filter(|t| t.town == Some(number) && t.property(thing::BUILT).as_f32() >= 1.0)
            .map(|t| (t.position, t.building));
        let wild = self.fixtures.iter();
        let wild = wild
            .filter(|f| f.town == Some(number) && f.built >= 1.0)
            .map(|f| (f.position, f.building));
        known
            .chain(wild)
            .filter_map(|(p, kind)| Some((flat(p, at), house(kind)?)))
            .filter(|(d, _)| *d < HOUSE)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, kind)| kind)
    }

    /// Chi gioca ha premuto a vuoto o su un edificio. Vero se il gesto serve a costruire.
    pub fn start_building(&mut self) -> bool {
        if let Some(plan) = self.hand.plan {
            if self.placeable() {
                self.lay(plan);
            }
            return true;
        }
        let at = self.hand.position;
        self.hand.raising = self.site_near(at);
        if self.hand.raising.is_some() {
            return true;
        }
        self.hand.pull = self.source(at).map(|kind| Pull { kind, from: at });
        self.hand.pull.is_some()
    }

    /// Chi gioca ha lasciato il tasto: la pianta già staccata resta in mano.
    pub(crate) fn stop_building(&mut self) {
        (self.hand.pull, self.hand.raising) = (None, None);
    }

    /// Una pianta diventa un cantiere.
    fn lay(&mut self, plan: u32) {
        let town = self.player_town;
        if let Some(t) = self.things.get_mut(&plan) {
            t.town = town;
            t.carried = false;
            t.home = t.position;
            t.set_property(thing::BUILT, Value::float(0.0), None);
        }
        (self.hand.plan, self.hand.held) = (None, None);
    }

    /// Vero se la pianta in mano si può posare lì.
    pub(crate) fn placeable(&self) -> bool {
        let Some(plan) = self.hand.plan else {
            return false;
        };
        let at = self.hand.position;
        let level = |x: f32, z: f32| match &self.ground {
            Some(ground) => ground(at[0] + x, at[2] + z),
            None => at[1],
        };
        let corners = [(-5.0, -5.0), (5.0, -5.0), (-5.0, 5.0), (5.0, 5.0)];
        let heights = corners.map(|(x, z)| level(x, z));
        let low = heights.into_iter().fold(f32::MAX, f32::min);
        let high = heights.into_iter().fold(f32::MIN, f32::max);
        // Spazio da lasciare attorno a ciò che c'è già.
        let room = |kind, building: Option<u32>| match kind {
            thing::TOWN => 19.0,
            thing::ABODE if house(building).is_some() => 9.0,
            thing::ABODE => 13.0,
            thing::FIELD => 11.0,
            thing::TREE | thing::ROCK => 5.0,
            _ => 0.0,
        };
        let free = |kind, building, p| flat(p, at) >= room(kind, building);
        let mut known = self.things.iter().filter(|(&id, t)| id != plan && !t.limbo);
        self.influence(at) > 0.0
            && low > self.water
            && high - low < SLOPE
            && known.all(|(_, t)| t.carried || free(t.kind, t.building, t.position))
            && (self.fixtures.iter()).all(|f| free(f.kind, f.building, f.position))
    }

    /// Butta via la pianta in mano.
    pub(crate) fn drop_plan(&mut self) {
        self.hand.pull = None;
        if let Some(plan) = self.hand.plan.take() {
            self.remove(plan);
            self.hand.held = None;
        }
    }

    /// Cantiere più vicino a un punto, se ci si è sopra.
    pub(crate) fn site_near(&self, at: Vec3) -> Option<u32> {
        let sites = self.things.iter().filter(|(_, t)| t.is_site());
        sites
            .map(|(&id, t)| (flat(t.position, at), id))
            .filter(|(d, _)| *d < HOUSE)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// Catasta di un cantiere.
    pub(crate) fn pile_of(&self, site: u32) -> Option<u32> {
        let own = |t: &Thing| t.serves == Some(site);
        self.things.iter().find(|(_, t)| own(t)).map(|(&id, _)| id)
    }

    /// Aggiunge legno alla catasta di un cantiere.
    pub(crate) fn stack(&mut self, site: u32, wood: f32) {
        let Some(t) = self.things.get(&site) else {
            return;
        };
        let ([x, y, z], town) = (t.position, t.town);
        let pile = self.pile_of(site).unwrap_or_else(|| {
            let (x, z) = (x + HOUSE, z + 2.0);
            let y = self.ground.as_ref().map_or(y, |g| g(x, z));
            let mut pile = Thing::new(thing::RESOURCE, WOOD, [x, y, z]);
            (pile.serves, pile.town) = (Some(site), town);
            let id = self.new_id().bits;
            self.things.insert(id, pile);
            id
        });
        if let Some(p) = self.things.get_mut(&pile) {
            p.store(WOOD, wood);
        }
    }

    /// Prende legno da un deposito e restituisce quanto ce n'era.
    fn draw(&mut self, from: Option<u32>, wood: f32) -> f32 {
        let Some(t) = from.and_then(|id| self.things.get_mut(&id)) else {
            return 0.0;
        };
        let taken = t.stored(WOOD).min(wood);
        t.store(WOOD, -taken);
        taken
    }

    /// Mette in opera del legno; ciò che avanza a casa finita torna nel Magazzino.
    fn raise(&mut self, site: u32, wood: f32) {
        let Some(t) = self.things.get_mut(&site).filter(|t| t.is_site()) else {
            return;
        };
        let cost = COST[house(t.building).unwrap_or(0) as usize];
        let built = t.property(thing::BUILT).as_f32() + wood / cost;
        // Le quantità sono decimali: l'ultimo pezzo può mancare di un soffio.
        let done = built > 0.999;
        let built = if done { 1.0 } else { built };
        t.set_property(thing::BUILT, Value::float(built), None);
        let town = t.town;
        if !done {
            return;
        }
        if let Some(pile) = self.pile_of(site) {
            let left = self.draw(Some(pile), f32::MAX);
            self.remove(pile);
            let storage = self.storage_of(town);
            if let Some(s) = storage.and_then(|s| self.things.get_mut(&s)) {
                s.store(WOOD, left);
            }
        }
    }

    /// Quante persone possono abitare in una città.
    pub(crate) fn beds(&self, town: Option<u32>) -> usize {
        let known = self.things.values().filter(|t| t.town == town);
        let known = known
            .filter(|t| t.kind == thing::ABODE && !t.is_site())
            .map(|t| t.building);
        let wild = self.fixtures.iter().filter(|f| f.town == town);
        let wild = wild.filter(|f| f.built >= 1.0).map(|f| f.building);
        let homes = known.chain(wild).filter_map(house);
        CAMP + homes.map(|k| BEDS[k as usize]).sum::<usize>()
    }

    fn missing_wood(&self, site: u32) -> f32 {
        self.things.get(&site).map_or(0.0, |t| {
            let cost = COST[house(t.building).unwrap_or(0) as usize];
            cost * (1.0 - t.property(thing::BUILT).as_f32())
        })
    }

    /// Piante in mano, Costruzione divina e cittadini che accorrono ai cantieri.
    pub(crate) fn construct(&mut self, dt: f32) {
        let at = self.hand.position;
        if let Some(pull) = &self.hand.pull {
            if flat(pull.from, at) > PULL {
                let kind = pull.kind;
                let mut plan = Thing::new(thing::ABODE, kind, at);
                plan.mesh = Some(self.house_model(kind));
                plan.building = Some(kind);
                plan.carried = true;
                let id = self.new_id().bits;
                self.things.insert(id, plan);
                self.hand.pull = None;
                self.hand.plan = Some(id);
                self.hand.shake = Shake {
                    at,
                    ..Shake::default()
                };
            }
        }
        if let Some(plan) = self.hand.plan {
            self.hand.held = Some(plan);
            let y = self.ground.as_ref().map_or(at[1], |g| g(at[0], at[2]));
            if let Some(t) = self.things.get_mut(&plan) {
                t.position = [at[0], y, at[2]];
            }
            if self.hand.shake.follow(at, self.clock) {
                self.drop_plan();
            }
        }
        if let Some(site) = self.hand.raising {
            let wood = (DIVINE * dt).min(self.missing_wood(site));
            let pile = self.pile_of(site);
            let mut used = self.draw(pile, wood);
            if used < wood {
                let town = self.things.get(&site).and_then(|t| t.town);
                let storage = self.storage_of(town);
                used += self.draw(storage, wood - used);
            }
            if used > 0.0 {
                self.raise(site, used);
            }
        }
        self.call_helpers();
    }

    fn call_helpers(&mut self) {
        let sites = self.things.iter().filter(|(_, t)| t.is_site());
        let sites: Vec<_> = sites.map(|(&id, t)| (id, t.town, t.position)).collect();
        for (_, town, place) in sites {
            if town.is_none_or(|n| self.jobs_off.contains(&(n, BUILDER_JOB))) {
                continue;
            }
            let here = |t: &&Thing| {
                (t.trade.as_ref()).is_some_and(|j| j.kind == HELPER && j.place == place)
            };
            let busy = self.things.values().filter(here).count();
            let idle = self.things.iter().filter(|(_, t)| {
                t.kind == thing::VILLAGER
                    && t.town == town
                    && t.trade.is_none()
                    && !(t.scripted || t.carried || t.limbo || t.is_dead() || t.busy())
            });
            let mut idle: Vec<_> = idle.map(|(&id, t)| (flat(t.position, place), id)).collect();
            idle.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, id) in idle.into_iter().take(HELPERS.saturating_sub(busy)) {
                if let Some(t) = self.things.get_mut(&id) {
                    t.trade = Some(Trade {
                        kind: HELPER,
                        place,
                        labour: None,
                    });
                }
            }
        }
    }

    /// Un passo del lavoro di chi costruisce; restituisce il prossimo.
    pub(crate) fn build(&mut self, id: u32, trade: &Trade, town: Option<u32>) -> Option<Labour> {
        let site = self.site_near(trade.place).or_else(|| {
            // Un Discepolo costruttore passa da un cantiere all'altro, chi dà una mano no.
            let sites = self.things.iter().filter(|(_, t)| t.is_site());
            sites
                .filter(|(_, t)| trade.kind == BUILDER && t.town == town)
                .map(|(&id, t)| (flat(t.position, trade.place), id))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, id)| id)
        });
        let Some(site) = site else {
            if let Some(t) = self.things.get_mut(&id) {
                (t.act, t.tool) = (None, None);
                if trade.kind == HELPER {
                    t.trade = None;
                }
            }
            return None;
        };
        let place = self.things[&site].position;
        if let Some(t) = self.things.get_mut(&id).and_then(|t| t.trade.as_mut()) {
            t.place = place;
        }
        let pile = self.pile_of(site);
        let ready = pile.is_some_and(|p| self.things[&p].stored(WOOD) > 0.0);
        match trade.labour {
            Some(Labour::Working(end)) if self.clock < end => return trade.labour,
            Some(Labour::Working(_)) => {
                let wood = self.draw(pile, PIECE.min(self.missing_wood(site)));
                if wood > 0.0 {
                    self.raise(site, wood);
                }
            }
            Some(Labour::Going) => {
                self.perform(id, "a_p_hammering", "m_generichammer");
                if let Some(t) = self.things.get_mut(&id) {
                    t.face(place);
                }
                return Some(Labour::Working(self.clock + TURN));
            }
            Some(Labour::Fetching) => {
                let storage = self.storage_of(town);
                let load = self.draw(storage, ARMFUL);
                if load <= 0.0 {
                    // Aspetta davanti al Magazzino che arrivi altro legno.
                    return trade.labour;
                }
                let to = self.beside(site);
                self.send(id, to);
                return Some(Labour::Carrying(load));
            }
            Some(Labour::Carrying(load)) => self.stack(site, load),
            None => {}
        }
        if ready || matches!(trade.labour, Some(Labour::Carrying(_))) {
            let to = self.beside(site);
            self.send(id, to);
            return Some(Labour::Going);
        }
        let storage = self.storage_of(town)?;
        let to = self.things.get(&storage)?;
        let to = to.door.unwrap_or(to.position);
        self.send(id, to);
        Some(Labour::Fetching)
    }

    /// Un punto attorno a un cantiere.
    fn beside(&mut self, site: u32) -> Vec3 {
        let turn = self.random(0.0, 359.0).to_radians();
        let mut at = self.things[&site].position;
        at[0] += turn.cos() * 5.5;
        at[2] += turn.sin() * 5.5;
        at
    }

    pub(crate) fn perform(&mut self, id: u32, clip: &str, tool: &'static str) {
        if let Some(t) = self.things.get_mut(&id) {
            t.act = Some(Act {
                clip: clip.to_owned(),
                time: 0.0,
                loops: -1.0,
            });
            t.tool = Some(tool);
        }
    }

    /// Quanti oggetti di un tipo ha una città, costruiti almeno fino a un certo punto.
    pub(crate) fn number_in(&self, kind: u32, sub: u32, town: u32, built: f32) -> usize {
        let Some(number) = self.things.get(&town).and_then(|t| t.town) else {
            return 0;
        };
        let any = sub == crate::fixture::ANY;
        let known = self.things.values().filter(|t| {
            t.kind == kind
                && t.town == Some(number)
                && (any || t.building.unwrap_or(t.sub_kind) == sub)
                && (kind != thing::ABODE || t.property(thing::BUILT).as_f32() >= built)
        });
        let wild = self.fixtures.iter().filter(|f| {
            f.kind == kind
                && f.town == Some(number)
                && (any || f.building == Some(sub))
                && f.built >= built
        });
        known.count() + wild.count()
    }

    /// Una casa della città, finita o ancora in cantiere.
    pub(crate) fn home(&mut self, town: u32, finished: bool) -> Option<u32> {
        let number = self.things.get(&town)?.town?;
        let fits = |t: &Thing| {
            t.town == Some(number)
                && house(t.building).is_some()
                && t.kind == thing::ABODE
                && t.is_site() != finished
        };
        let homes: Vec<u32> = (self.things.iter())
            .filter(|(_, t)| fits(t))
            .map(|(&id, _)| id)
            .collect();
        let last = homes.len().checked_sub(1)?;
        homes.get(self.random(0.0, last as f32) as usize).copied()
    }
}

impl Thing {
    /// Casa posata e non ancora finita.
    pub(crate) fn is_site(&self) -> bool {
        self.kind == thing::ABODE
            && !self.limbo
            && self.town.is_some()
            && house(self.building).is_some()
            && self.property(thing::BUILT).as_f32() < 1.0
    }
}
