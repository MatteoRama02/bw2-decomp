//! Gli edifici: piante da trascinare, cantieri, cataste e chi costruisce.
//!
//! I costi vengono da `GameBalanceBuilding.txt`; tempi e distanze sono scelti a occhio.

use crate::{
    thing, toolbar,
    town::{flat, Labour, Trade, BUILDER, HELPER, ORE, WOOD},
    Act, Thing, Vec3, World,
};
use bw2_script::vm::Value;

/// Legno e minerale per le case da A a E, quando le tabelle del gioco non ci sono.
const COST: [[f32; 2]; 5] = [
    [280.0, 0.0],
    [300.0, 0.0],
    [320.0, 0.0],
    [800.0, 200.0],
    [1200.0, 400.0],
];
/// Materiali degli edifici, nell'ordine dei costi.
const MATERIALS: [u32; 2] = [WOOD, ORE];
/// Meno di così è solo l'avanzo di un conto con i decimali.
const CRUMBS: f32 = 0.5;
/// Quanti tipi di edificio esistono.
pub(crate) const KINDS: u32 = 35;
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
/// Cittadini che vanno a dare una mano a un cantiere, e uno in più per ogni tanto materiale.
const HELPERS: usize = 3;
const SHARE: f32 = 300.0;
/// Mestiere di chi costruisce, nella numerazione di `SET_TOWN_JOB_AVAILABILITY`.
const BUILDER_JOB: u32 = 12;
/// Quanto oltre il bordo di un edificio si è ancora sopra di esso, e fin dove per il Centro città.
const EDGE: f32 = 2.0;
const CENTRE: f32 = 8.0;
/// Raggio dell'influenza del Centro città e di ogni altro edificio.
const INFLUENCE: (f32, f32) = (100.0, 40.0);
/// Quanto va trascinata la mano per staccare una pianta.
const PULL: f32 = 1.5;
/// Dislivello massimo sotto un edificio, rispetto al suo raggio.
const SLOPE: f32 = 0.65;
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
    pub(crate) fn from(at: Vec3) -> Self {
        Self {
            at,
            ..Self::default()
        }
    }

    pub(crate) fn follow(&mut self, to: Vec3, now: f32) -> bool {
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

/// Modello di un edificio di chi gioca, che è sempre a capo dei Greci. Mura, porte e campi si
/// posano in un altro modo.
fn model(kind: u32) -> Option<&'static str> {
    Some(match kind {
        0 => "m_greekabode_a",
        1 => "m_greekabode_b",
        2 => "m_greekabode_c",
        3 => "m_greekabode_d",
        4 => "m_greekabode_e",
        6 => "m_greekaltar",
        7 => "m_greekstoragepit",
        8 => "m_greekcreche",
        // Nessun file si chiama tempio greco, ma questo è uguale alla sua icona.
        10 => "m_greekshrine",
        11 => "m_greekinn",
        13 => "m_creaturepen",
        15 => "m_greekbarracks_melee",
        16 => "m_greekbarracks_archer",
        17 => "m_greek_catapultworkshop",
        19 => "m_greekuniversity",
        20 => "m_greekprison",
        21 => "m_greeksmelter",
        22 => "m_greekgranary",
        23 => "m_generic_lumbermill",
        24 => "m_greekmarket_pot",
        25 => "m_greekmarket_statue",
        26 => "m_greekmarket_flower",
        27 => "m_greekamphitheatre",
        28 => "m_greekgraveyard",
        29 => "m_greekretirement",
        30 => "m_greekbathhouse",
        _ => return None,
    })
}

/// Vero per ciò che si può costruire dalla barra o dal Centro città.
pub(crate) fn placeable(kind: u32) -> bool {
    model(kind).is_some()
}

/// Metà della larghezza di un edificio, a occhio.
fn radius(kind: Option<u32>) -> f32 {
    match kind {
        Some(0..=4) | None => 4.5,
        Some(10) => 12.0,
        Some(27) => 16.0,
        _ => 8.5,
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
        let near = |town: Option<u32>, built: f32, p: Vec3| {
            built >= 1.0 && flat(p, at) < INFLUENCE.1 && self.ours(town)
        };
        let mut known = self.things.values().filter(|t| t.kind == thing::ABODE);
        let mut wild = self.fixtures.iter().filter(|f| f.kind == thing::ABODE);
        let centre =
            |kind, town, p| kind == thing::TOWN && flat(p, at) < INFLUENCE.0 && self.ours(town);
        let mut towns = self.things.values();
        let mut wild_towns = self.fixtures.iter();
        let inside = towns.any(|t| centre(t.kind, t.town, t.position))
            || wild_towns.any(|f| centre(f.kind, f.town, f.position))
            || known.any(|t| near(t.town, t.property(thing::BUILT).as_f32(), t.position))
            || wild.any(|f| near(f.town, f.built, f.position));
        f32::from(u8::from(inside))
    }

    /// Legno e minerale per un edificio.
    fn cost(&self, kind: Option<u32>) -> [f32; 2] {
        let Some(kind) = kind else {
            return COST[0];
        };
        let house = COST.get(kind as usize).copied();
        let known = self.costs.get(&kind).map(|c| [c[0], c[1]]);
        known.or(house).unwrap_or([1000.0, 0.0])
    }

    /// Pianta in mostra sul Centro città, quando si può prendere: modello e posizione.
    pub fn blueprint(&self) -> Option<(String, Vec3)> {
        // Altezza del punto `bws_ep_tc_buildings` del modello.
        const TOP: f32 = 3.63;
        let model = model(self.menu?)?;
        let [x, y, z] = self.capital()?.1;
        Some((model.to_owned(), [x, y + TOP, z]))
    }

    /// Che pianta si stacca da qui: quella del Centro città o quella di un edificio finito.
    fn source(&self, at: Vec3) -> Option<u32> {
        let (number, centre) = self.capital()?;
        if flat(centre, at) < CENTRE {
            return self.menu.filter(|&k| placeable(k));
        }
        // Si copia ciò che si sa costruire; durante il tutorial, qualunque casa.
        let mine = |kind: Option<u32>| {
            kind.filter(|&k| {
                let taught = self.menu.is_some() && house(kind).is_some();
                let known = self.toolbar.builds && self.toolbar.state(k) == toolbar::OWNED;
                placeable(k) && (taught || known)
            })
        };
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
            .filter_map(|(p, kind)| Some((flat(p, at), mine(kind)?)))
            .filter(|(d, kind)| *d < radius(Some(*kind)) + EDGE)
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
        let wide = radius(self.things.get(&plan).and_then(|t| t.building));
        let corners = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)];
        let corners = corners.map(|(x, z): (f32, f32)| (x * wide, z * wide));
        let heights = corners.map(|(x, z)| level(x, z));
        let low = heights.into_iter().fold(f32::MAX, f32::min);
        let high = heights.into_iter().fold(f32::MIN, f32::max);
        // Spazio da lasciare attorno a ciò che c'è già.
        let room = |kind, building: Option<u32>| match kind {
            thing::TOWN => wide + 14.5,
            thing::ABODE => wide + radius(building),
            thing::FIELD => wide + 6.5,
            thing::TREE | thing::ROCK | thing::ORE_ROCK => wide + 0.5,
            _ => 0.0,
        };
        let free = |kind, building, p| flat(p, at) >= room(kind, building);
        let mut known = self.things.iter().filter(|(&id, t)| id != plan && !t.limbo);
        self.influence(at) > 0.0
            && low > self.water
            && high - low < SLOPE * wide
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
        let all: Box<dyn Iterator<Item = (&u32, &Thing)>> = match &self.shift {
            Some(s) => Box::new(
                s.sites
                    .iter()
                    .filter_map(|id| Some((id, self.things.get(id)?))),
            ),
            None => Box::new(self.things.iter()),
        };
        all.filter(|(_, t)| t.is_site())
            .map(|(&id, t)| (flat(t.position, at), id, radius(t.building) + EDGE))
            .filter(|(d, _, reach)| d < reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id, _)| id)
    }

    /// Catasta di un cantiere.
    pub(crate) fn pile_of(&self, site: u32) -> Option<u32> {
        if let Some(shift) = &self.shift {
            let pile = shift.piles.iter().find(|(s, _)| *s == site);
            return pile.map(|p| p.1).filter(|id| self.things.contains_key(id));
        }
        let own = |t: &Thing| t.serves == Some(site);
        self.things.iter().find(|(_, t)| own(t)).map(|(&id, _)| id)
    }

    /// Aggiunge legno o minerale alla catasta di un cantiere.
    pub(crate) fn stack(&mut self, site: u32, resource: u32, amount: f32) {
        let Some(t) = self.things.get(&site) else {
            return;
        };
        let ([x, y, z], town, wide) = (t.position, t.town, radius(t.building));
        let pile = self.pile_of(site).unwrap_or_else(|| {
            let (x, z) = (x + wide + EDGE, z + 2.0);
            let y = self.ground.as_ref().map_or(y, |g| g(x, z));
            let mut pile = Thing::new(thing::RESOURCE, WOOD, [x, y, z]);
            (pile.serves, pile.town) = (Some(site), town);
            let id = self.new_id().bits;
            self.things.insert(id, pile);
            if let Some(shift) = &mut self.shift {
                shift.piles.push((site, id));
            }
            id
        });
        if let Some(p) = self.things.get_mut(&pile) {
            p.store(resource, amount);
        }
    }

    /// Prende una risorsa da un deposito e restituisce quanta ce n'era.
    fn draw(&mut self, from: Option<u32>, resource: u32, amount: f32) -> f32 {
        let Some(t) = from.and_then(|id| self.things.get_mut(&id)) else {
            return 0.0;
        };
        let taken = t.stored(resource).min(amount);
        t.store(resource, -taken);
        taken
    }

    /// Quanto manca a un cantiere, da 0 a 1, e quanto costa in tutto.
    fn needs(&self, site: u32) -> (f32, [f32; 2]) {
        self.things.get(&site).map_or((0.0, [0.0; 2]), |t| {
            let left = 1.0 - t.property(thing::BUILT).as_f32();
            (left, self.cost(t.building))
        })
    }

    /// Mette in opera tante unità di materiale, legno e minerale in proporzione, finché ce n'è
    /// nei depositi dati.
    fn raise(&mut self, site: u32, amount: f32, from: &[Option<u32>]) {
        let (left, cost) = self.needs(site);
        let mut part = (amount / (cost[0] + cost[1]).max(1.0)).min(left);
        let has = |r| {
            let all = from.iter().flatten().filter_map(|id| self.things.get(id));
            all.map(|t| t.stored(r)).sum::<f32>()
        };
        for (r, c) in MATERIALS.into_iter().zip(cost).filter(|(_, c)| *c > 0.0) {
            part = part.min(has(r) / c);
        }
        if part <= 0.0 {
            return;
        }
        for (r, c) in MATERIALS.into_iter().zip(cost) {
            let mut due = c * part;
            for &id in from {
                due -= self.draw(id, r, due);
            }
        }
        // Le quantità sono decimali: l'ultimo pezzo può mancare di un soffio.
        let done = left - part < 0.001;
        let built = if done { 1.0 } else { 1.0 - left + part };
        let Some(t) = self.things.get_mut(&site) else {
            return;
        };
        t.set_property(thing::BUILT, Value::float(built), None);
        let town = t.town;
        // Ciò che avanza torna nel Magazzino.
        if let Some(pile) = self.pile_of(site).filter(|_| done) {
            let rest = MATERIALS.map(|r| self.draw(Some(pile), r, f32::MAX));
            self.remove(pile);
            let storage = self.storage_of(town);
            if let Some(s) = storage.and_then(|s| self.things.get_mut(&s)) {
                for (r, amount) in MATERIALS.into_iter().zip(rest) {
                    s.store(r, amount);
                }
            }
        }
    }

    /// Quanto materiale di ogni tipo serve ancora, e quanto ce n'è alla catasta.
    fn wanted(&self, site: u32) -> impl Iterator<Item = (u32, f32, f32)> {
        let (left, cost) = self.needs(site);
        let pile = self.pile_of(site).and_then(|p| self.things.get(&p));
        let piled = MATERIALS.map(|r| pile.map_or(0.0, |p| p.stored(r)));
        let all = MATERIALS.into_iter().zip(cost).zip(piled);
        all.map(move |((r, c), has)| (r, c * left, has))
            .filter(|(_, need, _)| *need > 0.0)
    }

    /// Ciò che manca del tutto alla catasta e non lascia lavorare.
    fn lacking(&self, site: u32) -> Option<u32> {
        let mut all = self.wanted(site);
        all.find(|(_, _, has)| *has < CRUMBS).map(|(r, ..)| r)
    }

    /// Ciò che conviene portare a un cantiere: quello di cui la catasta è più povera.
    fn load_for(&self, site: u32) -> Option<u32> {
        let short = self.wanted(site).filter(|(_, need, has)| need > has);
        let poorest = short.min_by(|a, b| (a.2 / a.1).total_cmp(&(b.2 / b.1)));
        poorest.map(|(r, ..)| r)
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

    /// Un oggetto degli script diventa un edificio finito di una città.
    pub fn found(&mut self, id: u32, kind: u32, town: u32) {
        if let Some(t) = self.things.get_mut(&id) {
            (t.building, t.town) = (Some(kind), Some(town));
            t.set_property(thing::BUILT, Value::float(1.0), None);
        }
    }

    /// Riassunto per chi prova il gioco: cibo, legno e minerale di chi gioca, e i suoi cantieri
    /// con ciò che manca.
    pub fn larders(&mut self) -> ([f32; 3], Vec<(u32, Vec3, f32)>) {
        let storage = self.storage_of(self.player_town);
        let storage = storage.and_then(|id| self.things.get(&id));
        let stock = [0, 1, 2].map(|r| storage.map_or(0.0, |t| t.stored(r)));
        let sites = self.things.values();
        let sites = sites.filter(|t| t.is_site() && t.town == self.player_town);
        let built = |t: &Thing| t.property(thing::BUILT).as_f32();
        let sites = sites.filter_map(|t| Some((t.building?, t.position, built(t))));
        (stock, sites.collect())
    }

    /// Mette in mano la pianta di un edificio.
    pub(crate) fn draw_plan(&mut self, kind: u32) {
        let Some(model) = model(kind).filter(|_| self.hand.held.is_none()) else {
            return;
        };
        let at = self.hand.position;
        let mut plan = Thing::new(thing::ABODE, kind, at);
        plan.mesh = Some(model.to_owned());
        plan.building = Some(kind);
        plan.carried = true;
        let id = self.new_id().bits;
        self.things.insert(id, plan);
        self.hand.pull = None;
        (self.hand.plan, self.hand.held) = (Some(id), Some(id));
        self.hand.shake = Shake {
            at,
            ..Shake::default()
        };
    }

    /// Piante in mano, Costruzione divina e cittadini che accorrono ai cantieri.
    pub(crate) fn construct(&mut self, dt: f32) {
        let at = self.hand.position;
        if let Some(pull) = &self.hand.pull {
            if flat(pull.from, at) > PULL {
                self.draw_plan(pull.kind);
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
            let town = self.things.get(&site).and_then(|t| t.town);
            let from = [self.pile_of(site), self.storage_of(town)];
            self.raise(site, DIVINE * dt, &from);
        }
        self.call_helpers();
    }

    fn call_helpers(&mut self) {
        let sites = self.things.iter().filter(|(_, t)| t.is_site());
        let sites: Vec<_> = sites.map(|(&id, t)| (id, t.town, t.position)).collect();
        if sites.is_empty() {
            return;
        }
        let helps = |t: &Thing| {
            let trade = t.trade.as_ref().filter(|j| j.kind == HELPER);
            trade.map(|j| j.place)
        };
        let helpers: Vec<Vec3> = self.things.values().filter_map(helps).collect();
        let idle = self.things.iter().filter(|(_, t)| {
            t.kind == thing::VILLAGER
                && t.trade.is_none()
                && !(t.scripted || t.carried || t.limbo || t.is_dead() || t.busy())
        });
        let mut idle: Vec<_> = idle.map(|(&id, t)| (id, t.town, t.position)).collect();
        for (site, town, place) in sites {
            if town.is_none_or(|n| self.jobs_off.contains(&(n, BUILDER_JOB))) {
                continue;
            }
            let busy = helpers.iter().filter(|p| **p == place).count();
            let cost = self.needs(site).1;
            let wanted = HELPERS.max(((cost[0] + cost[1]) / SHARE) as usize);
            if busy >= wanted {
                continue;
            }
            let near = idle.iter().filter(|(_, n, _)| *n == town);
            let mut near: Vec<_> = near.map(|&(id, _, at)| (flat(at, place), id)).collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, id) in near.into_iter().take(wanted - busy) {
                idle.retain(|p| p.0 != id);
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
        match trade.labour {
            Some(Labour::Working(end)) if self.clock < end => return trade.labour,
            Some(Labour::Working(_)) => {
                let pile = self.pile_of(site);
                self.raise(site, PIECE, &[pile]);
            }
            Some(Labour::Going) => {
                self.perform(id, "a_p_hammering", "m_generichammer");
                if let Some(t) = self.things.get_mut(&id) {
                    t.face(place);
                }
                return Some(Labour::Working(self.clock + TURN));
            }
            Some(Labour::Fetching) => {
                if let Some(resource) = self.load_for(site) {
                    let storage = self.storage_of(town);
                    let load = self.draw(storage, resource, ARMFUL);
                    if load <= 0.0 {
                        // Aspetta davanti al Magazzino che ne arrivi altro.
                        return trade.labour;
                    }
                    let to = self.beside(site);
                    self.send(id, to);
                    return Some(Labour::Carrying(resource, load));
                }
            }
            Some(Labour::Carrying(resource, load)) => self.stack(site, resource, load),
            None => {}
        }
        if self.site_done(site) {
            return None;
        }
        if self.lacking(site).is_none() {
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

    fn site_done(&self, site: u32) -> bool {
        self.things.get(&site).is_none_or(|t| !t.is_site())
    }

    /// Un punto attorno a un cantiere.
    fn beside(&mut self, site: u32) -> Vec3 {
        let turn = self.random(0.0, 359.0).to_radians();
        let mut at = self.things[&site].position;
        let wide = radius(self.things[&site].building) + 1.0;
        at[0] += turn.cos() * wide;
        at[2] += turn.sin() * wide;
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

    /// Ogni città con un padrone: numero, giocatore, abitanti, edifici finiti e cantieri.
    pub fn towns(&self) -> Vec<(u32, u32, usize, [usize; 2])> {
        let mut all: Vec<u32> = self
            .owners
            .keys()
            .copied()
            .chain(self.player_town)
            .collect();
        all.sort_unstable();
        all.dedup();
        let census = |n: u32| {
            let own = |t: &&Thing| t.town == Some(n) && !t.is_dead();
            let mine = || self.things.values().filter(own);
            let people = mine().filter(|t| t.is_person()).count();
            let sites = mine().filter(|t| t.is_site()).count();
            let known = mine().filter(|t| t.kind == thing::ABODE).count() - sites;
            let wild = self.fixtures.iter();
            let wild = wild.filter(|f| f.kind == thing::ABODE && f.town == Some(n));
            let done = known + wild.filter(|f| f.built >= 1.0).count();
            (n, self.side(Some(n)), people, [done, sites])
        };
        all.into_iter().map(census).collect()
    }

    /// Quanti oggetti di un tipo ha una città, costruiti almeno fino a un certo punto.
    pub(crate) fn number_in(&self, kind: u32, sub: u32, town: u32, built: f32) -> usize {
        let Some(number) = self.things.get(&town).and_then(|t| t.town) else {
            return 0;
        };
        // Degli abitanti lo zero li vuole tutti: chi nasce così non ha un sottotipo a parte.
        let any = sub == crate::fixture::ANY || (kind == thing::VILLAGER && sub == 0);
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
    /// Edificio posato e non ancora finito.
    pub(crate) fn is_site(&self) -> bool {
        self.kind == thing::ABODE
            && !self.limbo
            && self.town.is_some()
            && self.building.is_some_and(placeable)
            && self.property(thing::BUILT).as_f32() < 1.0
    }
}
