//! I plotoni: si reclutano con le bandiere dell'Armeria e si comandano con la propria.
//!
//! Grandezza, costo e tempo di conquista sono scelti a occhio: le tabelle non hanno intestazioni.

use crate::{
    battle::{ENEMY, HEED, LEVELS},
    building::Shake,
    siege::WORKSHOP,
    thing,
    town::flat,
    town::ORE,
    walls::Leg,
    Act, Thing, Vec3, World,
};
use std::collections::{HashMap, HashSet, VecDeque};

/// Uomini di un plotone normale, e quanti ne bastano per formarne uno.
pub(crate) const MEN: usize = 20;
const FEWEST: usize = 5;
/// Minerale per armare un uomo.
pub(crate) const ORE_EACH: f32 = 25.0;
/// Tipo dell'Armeria fra gli edifici.
const ARMOURY: u32 = 15;
const ARCHERY: u32 = 16;
/// Dove sta la bandiera nel modello dell'Armeria: in cima alla torre.
const ROOF: Vec3 = [-3.6, 8.0, -0.2];
const DOOR: Vec3 = [2.5, 0.0, 8.5];
/// Quanto è alta la bandiera sopra il plotone.
const ALOFT: f32 = 2.5;
const BANNER: &str = "m_bannergreekmelee";
const BOWS: &str = "m_bannergreekranged";
/// Passo di marcia, in unità al turno.
pub(crate) const MARCH: f32 = 0.2;
/// Distanza fra un uomo e l'altro, e uomini per fila.
const GAP: f32 = 1.5;
const FILE: usize = 5;
/// Oltre questi uomini la formazione è un quadrato.
const CROWD: usize = 100;
/// Quanto vicino a un Centro città lo si sta indicando, e da quanto vicino lo si conquista.
const POINTED: f32 = 14.0;
/// Trascinando si aggiunge una fila ogni tanto spazio, dopo un primo tratto che non conta.
const LOOSE: f32 = 3.0;
const ROW: f32 = 1.0;
/// Da quanto vicino due plotoni si uniscono.
const BESIDE: f32 = 12.0;
const SIEGE: f32 = 25.0;
/// Quanto davanti al Centro città si schierano.
const BEFORE: f32 = 16.0;
/// Secondi che un plotone intero impiega a conquistare una città.
const TAKING: f32 = 30.0;
/// Giocatori: chi gioca, il nemico e nessuno.
pub(crate) const PLAYER: u32 = 0;
pub(crate) const NEUTRAL: u32 = 7;
/// Azioni dei plotoni per gli script: voltarsi verso un punto e conquistare una città.
pub(crate) const FACE: u32 = 38;
const TAKE: u32 = 21;
const ATTACK: [u32; 2] = [14, 28];
/// Ordini in coda al massimo. Uno script dell'isola 4 guarda la coda del plotone sbagliato e
/// aggiunge lo stesso giro a ogni turno.
const QUEUE: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Order {
    Go(Vec3),
    /// Voltarsi verso un punto senza muoversi.
    Face(Vec3),
    /// Una città: il suo numero, il posto e l'oggetto indicato dagli script.
    Take(u32, Vec3, Option<u32>),
    /// Un plotone nemico, e dov'era quando ci si è messi in marcia.
    Fight(u32, Vec3),
    /// Un plotone amico a cui unirsi, e dov'è.
    Join(u32, Vec3),
}

impl Order {
    fn place(&self) -> Vec3 {
        match self {
            Order::Go(at)
            | Order::Face(at)
            | Order::Take(_, at, _)
            | Order::Fight(_, at)
            | Order::Join(_, at) => *at,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Platoon {
    pub id: u32,
    pub flag: u32,
    /// I predoni non ne hanno una.
    pub town: Option<u32>,
    /// Il giocatore scelto dagli script; se manca conta la città.
    pub owner: Option<u32>,
    /// Riga della tabella dei soldati, che comprende il livello.
    pub kind: usize,
    pub men: Vec<u32>,
    /// Chi deve ancora passare dall'Armeria a prendere le armi, e dov'è la porta.
    pub unarmed: HashSet<u32>,
    pub door: Vec3,
    pub orders: VecDeque<Order>,
    /// Direzione in cui sono schierati.
    pub ahead: [f32; 2],
    /// Ultimo ordine per cui si è già in marcia.
    pub marching: Option<Order>,
    /// Tappe per girare attorno alle mura.
    pub legs: VecDeque<Leg>,
    /// Nemici uccisi.
    pub kills: u32,
    /// Plotone con cui sta combattendo.
    pub foe: Option<u32>,
    /// Avversario di ognuno, e quando colpirà di nuovo.
    pub duels: HashMap<u32, (u32, f32)>,
    /// Affronta i nemici che vede.
    pub wary: bool,
    /// Lascia stare i plotoni di chi gioca, se non lo attaccano.
    pub spares: bool,
    /// Città che difende.
    pub guards: Option<u32>,
    /// Fino a quando un ordine vale più dei nemici vicini.
    pub heed: f32,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Army {
    pub platoons: Vec<Platoon>,
    /// Bandiera di ogni Armeria.
    roofs: HashMap<u32, u32>,
    /// Bandiera in mano a chi gioca.
    pub banner: Option<u32>,
    /// Armeria di cui si sta scegliendo quanti uomini arruolare, posto indicato e uomini.
    pitch: Option<(u32, Vec3, usize)>,
    /// Bandiere posate finora.
    pub dropped: u32,
    /// Quanto è avanti la conquista di ogni città, da 0 a 1.
    taking: HashMap<u32, (f32, u32)>,
    /// Quando una città è stata presa l'ultima volta, e a chi.
    captured: HashMap<u32, (f32, u32)>,
    /// Città prese con la forza.
    pub stormed: HashSet<u32>,
    /// Percorsi preparati dagli script.
    pub routes: HashMap<u32, Vec<Vec3>>,
    /// Soldati caduti, e quando.
    pub fallen: Vec<(u32, f32)>,
    /// Livello dei nuovi plotoni di chi gioca.
    pub start: u32,
    /// Lo stesso per gli arcieri, contando prima i dieci livelli da mischia.
    pub archers: u32,
    /// Frecce in volo: da dove, verso dove e da quanti secondi.
    pub arrows: Vec<(Vec3, Vec3, f32)>,
    /// Città che gli script non lasciano conquistare con la forza.
    pub shielded: HashSet<u32>,
}

/// Posto di un uomo nella formazione, che guarda nella direzione data.
pub(crate) fn rank(at: Vec3, [fx, fz]: [f32; 2], i: usize, men: usize) -> Vec3 {
    // Un plotone enorme in fila per cinque arriverebbe alla battaglia pochi uomini alla volta.
    let wide = if men > CROWD {
        (men as f32).sqrt().ceil() as usize
    } else {
        FILE
    };
    let side = (i % wide) as f32 - (wide - 1) as f32 / 2.0;
    let back = (i / wide) as f32 - (men.div_ceil(wide) - 1) as f32 / 2.0;
    let (side, back) = (side * GAP, back * GAP);
    [
        at[0] - fz * side - fx * back,
        at[1],
        at[2] + fx * side - fz * back,
    ]
}

impl World {
    /// Vero per la città di chi gioca e per quelle che ha conquistato.
    pub(crate) fn ours(&self, town: Option<u32>) -> bool {
        town.is_some_and(|n| self.player_town == Some(n) || self.owners.get(&n) == Some(&PLAYER))
    }

    /// Di chi è una cosa, per gli script: 0 chi gioca, 1 il nemico.
    pub(crate) fn owner(&self, id: u32) -> Option<f32> {
        let t = self.things.get(&id)?;
        if t.kind == thing::PLATOON {
            let p = self.platoon(id);
            return Some(p.map_or(ENEMY, |p| self.flock_side(p)) as f32);
        }
        let town = self.migrating_to(id).or(t.town)?;
        if self.ours(Some(town)) {
            return Some(PLAYER as f32);
        }
        Some(self.owners.get(&town).copied().unwrap_or(NEUTRAL) as f32)
    }

    pub(crate) fn platoon(&self, id: u32) -> Option<&Platoon> {
        self.army.platoons.iter().find(|p| p.id == id)
    }

    /// Bandiera in mano: il modello e dove disegnarla.
    pub fn banner(&self) -> Option<(String, Vec3)> {
        // Mentre si sceglie quanti uomini arruolare è piantata a terra.
        let at = match self.army.pitch {
            Some((_, at, _)) => at,
            None => self.army.banner.map(|_| self.hand.position)?,
        };
        let [x, y, z] = at;
        Some((BANNER.to_owned(), [x, y + 0.5, z]))
    }

    /// Chi gioca ha premuto: vero se il gesto riguarda una bandiera dell'esercito.
    pub(crate) fn press_banner(&mut self, over: Option<u32>) -> bool {
        if let Some(flag) = self.army.banner {
            let shop = |a: &u32| self.things.get(a).and_then(|t| t.building) == Some(WORKSHOP);
            match self.armoury_of(flag).filter(|a| !shop(a)) {
                // Tenendo premuto e trascinando si sceglie quanto sarà grande il plotone.
                Some(armoury) => {
                    self.army.banner = None;
                    self.army.pitch = Some((armoury, self.hand.position, 0));
                }
                None => self.command(),
            }
            return true;
        }
        // Le bandiere dei nemici non si prendono.
        let flag = over.is_some_and(|id| {
            let mut all = self.army.platoons.iter();
            match all.find(|p| p.flag == id) {
                Some(p) => self.flock_side(p) == PLAYER,
                None => self.armoury_of(id).is_some() || self.engine_of(id).is_some(),
            }
        });
        if flag {
            self.army.banner = over;
            self.hand.shake = Shake::from(self.hand.position);
        }
        flag
    }

    /// Uomini che si stanno per arruolare, finché chi gioca tiene premuto.
    pub fn drafting(&self) -> Option<usize> {
        self.army.pitch.map(|(.., men)| men)
    }

    /// Più la mano si allontana dalla tenda, più il plotone è grande.
    fn measure(&mut self) {
        let Some((armoury, at, _)) = self.army.pitch else {
            return;
        };
        let far = (flat(self.hand.position, at) - LOOSE).max(0.0);
        let want = MEN + FILE * (far / ROW) as usize;
        let town = self.things.get(&armoury).and_then(|a| a.town);
        let men = town.map_or(0, |n| want.min(self.affordable(n)));
        self.army.pitch = Some((armoury, at, men));
    }

    /// Chi gioca ha lasciato il tasto: il plotone scelto si recluta.
    pub(crate) fn pitch_tent(&mut self) {
        self.measure();
        if let Some((armoury, at, men)) = self.army.pitch.take() {
            self.army.dropped += 1;
            self.recruit(armoury, at, men);
        }
    }

    /// Un altro plotone di chi gioca, della stessa arma, indicato dalla mano.
    fn friend_under(&self, id: u32) -> Option<u32> {
        let over = self.hand.over?;
        let arm = self.platoon(id)?.kind / LEVELS;
        let mut all = self.army.platoons.iter();
        let friend = all.find(|p| p.flag == over || p.men.contains(&over))?;
        let same = friend.kind / LEVELS == arm && self.flock_side(friend) == PLAYER;
        (same && friend.id != id).then_some(friend.id)
    }

    /// Posa la bandiera in mano: chi la segue obbedisce.
    pub(crate) fn command(&mut self) {
        let Some(flag) = self.army.banner.take() else {
            return;
        };
        let at = self.hand.position;
        self.army.dropped += 1;
        if let Some(engine) = self.engine_of(flag) {
            self.point_engine(engine, at);
            return;
        }
        if let Some(armoury) = self.armoury_of(flag) {
            if self.things.get(&armoury).and_then(|t| t.building) == Some(WORKSHOP) {
                self.buy_engine(armoury, at);
                return;
            }
            self.recruit(armoury, at, MEN);
            return;
        }
        let Some(p) = self.army.platoons.iter().find(|p| p.flag == flag) else {
            return;
        };
        let id = p.id;
        let over_armoury = self.army.roofs.keys().any(|a| {
            let near = |t: &Thing| flat(t.position, at) < 10.0;
            self.things.get(a).is_some_and(near)
        });
        if over_armoury {
            self.disband(id);
            return;
        }
        let foe = self.hostile_near(PLAYER, at, POINTED);
        let foe = foe.or_else(|| self.hostile_engine(PLAYER, at, POINTED));
        let order = match (foe, self.town_at(at)) {
            // Fra una città e chi le sta vicino vale il bersaglio più vicino al clic.
            (Some(foe), town)
                if town.is_none_or(|(_, c)| flat(c, at) > flat(self.position(foe), at)) =>
            {
                Order::Fight(foe, at)
            }
            (_, Some((number, place))) => Order::Take(number, place, None),
            _ => match self.friend_under(id) {
                Some(friend) => Order::Join(friend, self.position(friend)),
                None => Order::Go(at),
            },
        };
        let heed = match order {
            Order::Go(_) | Order::Join(..) => self.clock + HEED,
            _ => 0.0,
        };
        if let Some(p) = self.army.platoons.iter_mut().find(|p| p.id == id) {
            p.orders = VecDeque::from([order]);
            p.heed = heed;
        }
    }

    fn armoury_of(&self, flag: u32) -> Option<u32> {
        let mut roofs = self.army.roofs.iter();
        roofs.find(|(_, &f)| f == flag).map(|(&a, _)| a)
    }

    /// Una città di altri il cui centro è in quel punto.
    fn town_at(&self, at: Vec3) -> Option<(u32, Vec3)> {
        let known = self.things.values().filter(|t| t.kind == thing::TOWN);
        let known = known.filter_map(|t| Some((t.town?, t.position)));
        let wild = self.fixtures.iter().filter(|f| f.kind == thing::TOWN);
        known
            .chain(wild.filter_map(|f| Some((f.town?, f.position))))
            .filter(|(n, p)| !self.ours(Some(*n)) && flat(*p, at) < POINTED)
            .min_by(|a, b| flat(a.1, at).total_cmp(&flat(b.1, at)))
    }

    /// Quanti uomini una città può arruolare e armare.
    fn affordable(&mut self, town: u32) -> usize {
        let storage = self.storage_of(Some(town));
        let ore = storage
            .and_then(|s| self.things.get(&s))
            .map_or(0.0, |s| s.stored(ORE));
        self.recruits(town).len().min((ore / ORE_EACH) as usize)
    }

    /// Forma un plotone con gli adulti più vicini all'Armeria, se c'è minerale per armarli.
    fn recruit(&mut self, armoury: u32, at: Vec3, want: usize) {
        let Some(a) = self.things.get(&armoury) else {
            return;
        };
        let (Some(town), here, door) = (a.town, a.position, a.place(DOOR)) else {
            return;
        };
        let rank_of = match a.building {
            Some(ARCHERY) => self.army.archers.max(10),
            _ => self.army.start,
        };
        let door = self.on_ground(door);
        // I Discepoli lasciano il loro mestiere solo se non c'è nessun altro.
        let trade = |id| matches!(self.trade_of(id), 1..);
        let mut men: Vec<(bool, f32, u32)> = self
            .recruits(town)
            .into_iter()
            .map(|id| (trade(id), flat(self.position(id), here), id))
            .collect();
        men.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let storage = self.storage_of(Some(town));
        let count = want.min(self.affordable(town));
        if count < FEWEST {
            return;
        }
        if let Some(s) = storage.and_then(|s| self.things.get_mut(&s)) {
            s.store(ORE, -(count as f32 * ORE_EACH));
        }
        let men: Vec<u32> = men.into_iter().take(count).map(|(.., id)| id).collect();
        let id = self.new_id().bits;
        let mut platoon = Thing::new(thing::PLATOON, 0, here);
        platoon.town = Some(town);
        self.things.insert(id, platoon);
        for (i, &m) in men.iter().enumerate() {
            if let Some(t) = self.things.get_mut(&m) {
                (t.trade, t.tool, t.platoon) = (None, None, Some(id));
            }
            let to = rank(door, [1.0, 0.0], i, 1);
            self.send(m, self.on_ground([to[0], to[1], door[2]]));
        }
        let kind = self.kind_in(town, rank_of);
        let unarmed = men.iter().copied().collect();
        self.muster(id, Some(town), kind, men, unarmed, door);
        self.enqueue(id, Some(Order::Go(at)));
    }

    pub(crate) fn raise_flag(&mut self, at: Vec3, town: Option<u32>, mesh: &str) -> u32 {
        let mut flag = Thing::new(thing::BANNER, 0, at);
        flag.mesh = Some(mesh.into());
        flag.town = town;
        flag.facing = [0.0, 1.0];
        let id = self.new_id().bits;
        self.things.insert(id, flag);
        id
    }

    /// I soldati tornano abitanti.
    pub(crate) fn disband(&mut self, id: u32) {
        let Some(i) = self.army.platoons.iter().position(|p| p.id == id) else {
            return;
        };
        let p = self.army.platoons.remove(i);
        for m in p.men {
            if let Some(t) = self.things.get_mut(&m) {
                (t.platoon, t.mesh, t.gait, t.tool) = (None, None, None, None);
                t.properties.remove(&thing::SPEED);
                t.walk = None;
            }
        }
        if self.army.banner == Some(p.flag) {
            self.army.banner = None;
        }
        self.remove(p.flag);
        self.remove(p.id);
    }

    /// Un momento della vita dell'esercito.
    pub(crate) fn drill(&mut self, dt: f32) {
        self.keep_roofs();
        self.battle();
        self.measure();
        if self.army.banner.is_some() && self.hand.shake.follow(self.hand.position, self.clock) {
            self.army.banner = None;
        }
        let mut taken: HashMap<u32, (f32, u32)> = HashMap::new();
        let mut platoons = std::mem::take(&mut self.army.platoons);
        let mut lost = Vec::new();
        for p in &mut platoons {
            let alive = |id: &u32| self.things.get(id).is_some_and(|t| !t.is_dead());
            p.men.retain(alive);
            if p.men.is_empty() || !self.things.contains_key(&p.id) {
                lost.push(p.id);
                continue;
            }
            if self.away(p.id) {
                continue;
            }
            self.arm(p);
            self.gather_round(p);
            if p.foe.is_some() {
                continue;
            }
            if let Some((town, men)) = self.obey(p, dt) {
                let side = self.flock_side(p);
                let entry = taken.entry(town).or_insert((0.0, side));
                if entry.1 == side {
                    entry.0 += men as f32 / MEN as f32;
                }
            }
        }
        self.army.platoons = platoons;
        for id in lost {
            self.disband(id);
        }
        self.join_up();
        // Senza più soldati attorno la città si riprende subito.
        self.army
            .taking
            .retain(|town, (_, side)| taken.get(town).is_some_and(|t| t.1 == *side));
        for (town, (strength, side)) in taken {
            let (done, _) = self.army.taking.entry(town).or_insert((0.0, side));
            *done += strength * dt * self.speed / TAKING;
            if *done >= 1.0 {
                self.conquer(town, side);
            }
        }
    }

    /// Chi ha raggiunto il plotone a cui deve unirsi ne entra a far parte.
    fn join_up(&mut self) {
        let here = |p: &Platoon| match p.orders.front() {
            Some(&Order::Join(into, _)) => {
                let far = flat(self.position(p.id), self.position(into));
                (far < BESIDE && self.platoon(into).is_some()).then_some((p.id, into))
            }
            _ => None,
        };
        let pairs: Vec<(u32, u32)> = self.army.platoons.iter().filter_map(here).collect();
        for (from, into) in pairs {
            self.merge(from, into);
        }
    }

    /// Ogni Armeria finita di chi gioca ha la sua bandiera.
    fn keep_roofs(&mut self) {
        let ready = |t: &Thing| {
            matches!(t.building, Some(ARMOURY | ARCHERY | WORKSHOP)) && !t.carried && !t.is_site()
        };
        let armouries = self.things.iter();
        let armouries: Vec<(u32, u32, Vec3)> = armouries
            .filter(|(_, t)| ready(t) && self.ours(t.town))
            .filter_map(|(&id, t)| Some((id, t.town?, t.place(ROOF))))
            .collect();
        let gone: Vec<u32> = self.army.roofs.keys().copied().collect();
        for id in gone {
            if !armouries.iter().any(|a| a.0 == id) {
                let flag = self.army.roofs.remove(&id);
                flag.into_iter().for_each(|f| self.remove(f));
            }
        }
        for (id, town, at) in armouries {
            if !self.army.roofs.contains_key(&id) {
                let mesh = match self.things[&id].building {
                    Some(ARCHERY) => BOWS,
                    // I Greci non hanno una bandiera per le catapulte.
                    Some(WORKSHOP) => "m_bannergeneric",
                    _ => BANNER,
                };
                let flag = self.raise_flag(at, Some(town), mesh);
                self.army.roofs.insert(id, flag);
            }
        }
    }

    /// Chi è arrivato alla porta dell'Armeria ne esce soldato.
    fn arm(&mut self, p: &mut Platoon) {
        let (door, men, kind) = (p.door, &p.men, p.kind);
        let mut ready = Vec::new();
        p.unarmed.retain(|id| {
            if !men.contains(id) {
                return false;
            }
            let Some(t) = self.things.get_mut(id) else {
                return false;
            };
            if t.carried || flat(t.position, door) > 5.0 {
                return true;
            }
            t.walk = None;
            ready.push(*id);
            false
        });
        ready.into_iter().for_each(|id| self.dress(id, kind));
        let late: Vec<u32> = p.unarmed.iter().copied().collect();
        for id in late {
            let t = &self.things[&id];
            if t.walk.is_none() && !t.carried {
                self.send(id, door);
            }
        }
        // I nuovi soldati si mettono in fila con gli altri.
        if !p.unarmed.is_empty() {
            p.marching = None;
        }
    }

    /// Il plotone sta dove stanno i suoi uomini, con la bandiera sopra.
    fn gather_round(&mut self, p: &Platoon) {
        let men = p.men.iter().filter_map(|id| self.things.get(id));
        let sum = men.fold([0.0; 3], |a: Vec3, t| {
            std::array::from_fn(|i| a[i] + t.position[i])
        });
        let at: Vec3 = sum.map(|v| v / p.men.len() as f32);
        let ours = self.flock_side(p) == PLAYER;
        if let Some(t) = self.things.get_mut(&p.id) {
            t.position = at;
        }
        if let Some(t) = self.things.get_mut(&p.flag) {
            t.position = [at[0], at[1] + ALOFT, at[2]];
            t.fixed = !ours;
        }
    }

    /// Esegue il primo ordine; se sta conquistando una città dice quale e con quanti uomini.
    fn obey(&mut self, p: &mut Platoon, dt: f32) -> Option<(u32, usize)> {
        // Chi insegue corregge la strada, e si ferma quando il nemico non c'è più.
        let ours = self.flock_side(p) == PLAYER;
        if let Some(Order::Join(friend, at)) = p.orders.front_mut() {
            match self.things.get(friend).map(|t| t.position) {
                Some(now) if flat(now, *at) > 8.0 => *at = now,
                Some(_) => {}
                None => {
                    p.orders.pop_front();
                    p.marching = None;
                }
            }
        }
        if let Some(Order::Fight(foe, at)) = p.orders.front_mut() {
            match self.things.get(foe).map(|t| t.position) {
                Some(now) if flat(now, *at) > 8.0 => *at = now,
                Some(_) => {}
                None => {
                    let at = *at;
                    p.orders.pop_front();
                    p.marching = None;
                    // Se è caduto per mano di altri, i nostri arrivano comunque fin lì. Gli script
                    // invece contano gli ordini rimasti e ne danno di nuovi.
                    if ours && flat(self.position(p.id), at) > 8.0 {
                        p.orders.push_front(Order::Go(at));
                    }
                }
            }
        }
        let order = p.orders.front()?.clone();
        let goal = order.place();
        let armed = |id: &&u32| !p.unarmed.contains(id);
        let men: Vec<u32> = p.men.iter().filter(armed).copied().collect();
        if let Order::Face(at) = order {
            // Si rischierano sul posto: nessuno cammina verso quel punto.
            if p.marching.as_ref() != Some(&order) {
                let here = self.position(p.id);
                let far = flat(here, at);
                if far > 1.0 {
                    p.ahead = [(at[0] - here[0]) / far, (at[2] - here[2]) / far];
                }
                for (i, &id) in men.iter().enumerate() {
                    let to = rank(here, p.ahead, i, p.men.len());
                    self.send(id, self.on_ground(to));
                }
                p.legs.clear();
                p.marching = Some(order);
            } else if men.iter().all(|id| self.things[id].walk.is_none()) {
                p.orders.pop_front();
                p.marching = None;
            }
            return None;
        }
        if p.marching.as_ref() != Some(&order) {
            let here = self.position(p.id);
            // Finché si reclutano uomini si aspetta davanti all'Armeria.
            p.legs = if p.unarmed.is_empty() {
                self.way(here, goal, self.flock_side(p)).into()
            } else {
                VecDeque::new()
            };
            let last = p.legs.iter().rev().find_map(|l| match l {
                Leg::To(at) => Some(*at),
                Leg::Break(_) => None,
            });
            let here = last.unwrap_or(here);
            let far = flat(here, goal);
            // Se è già arrivato resta voltato dalla parte di prima.
            if far > 1.0 {
                p.ahead = [(goal[0] - here[0]) / far, (goal[2] - here[2]) / far];
            }
            // Una città si assedia da davanti, non da dentro il suo Centro.
            let short = match order {
                Order::Go(_) | Order::Face(_) | Order::Fight(..) | Order::Join(..) => 0.0,
                Order::Take(..) => BEFORE,
            };
            let ahead = p.ahead;
            let goal = [
                goal[0] - ahead[0] * short,
                goal[1],
                goal[2] - ahead[1] * short,
            ];
            if !p.legs.is_empty() {
                p.legs.push_back(Leg::To(self.on_ground(goal)));
                p.marching = Some(order);
                p.legs.push_front(Leg::To(self.position(p.id)));
                return None;
            }
            for (i, &id) in men.iter().enumerate() {
                let to = self.on_ground(rank(goal, ahead, i, p.men.len()));
                // Durante il reclutamento chi è già in fila non riparte ogni volta.
                let there = self.things.get(&id);
                let still = there.is_some_and(|t| t.carried || t.walk.is_some());
                if !p.unarmed.is_empty() && (still || flat(self.position(id), to) < 4.0) {
                    continue;
                }
                self.send(id, to);
            }
            if p.unarmed.is_empty() {
                p.marching = Some(order.clone());
            }
            return None;
        }
        let moving = men.iter().any(|id| self.things[id].walk.is_some());
        if self.stride(p, &men, moving, dt) {
            return None;
        }
        match order {
            Order::Go(_) | Order::Fight(..) | Order::Join(..) if !moving => {
                p.orders.pop_front();
                p.marching = None;
                None
            }
            Order::Go(_) | Order::Face(_) | Order::Fight(..) | Order::Join(..) => None,
            Order::Take(town, ..) => {
                if self.side(Some(town)) == self.flock_side(p) {
                    p.orders.pop_front();
                    p.marching = None;
                    for (i, id) in men.iter().enumerate() {
                        if let Some(t) = self.things.get_mut(id) {
                            t.act = Some(Act {
                                clip: format!("a_p_meleecombat_celebrate0{}", i % 5 + 1),
                                time: 0.0,
                                loops: 1.0,
                            });
                        }
                    }
                    return None;
                }
                let near = |id: &&u32| flat(self.position(**id), goal) < SIEGE;
                let near = men.iter().filter(near).count();
                let open = !self.army.shielded.contains(&town);
                (open && near > 0).then_some((town, near))
            }
        }
    }

    /// Segue le tappe attorno alle mura; falso quando resta solo l'arrivo.
    fn stride(&mut self, p: &mut Platoon, men: &[u32], moving: bool, dt: f32) -> bool {
        const THERE: f32 = 3.0;
        let done = match p.legs.front() {
            None => return false,
            Some(Leg::To(at)) => !moving || flat(self.position(p.id), *at) < THERE,
            Some(Leg::Break(gate)) => self.batter(*gate, men, self.flock_side(p), dt),
        };
        if done {
            p.legs.pop_front();
            if let Some(Leg::To(to)) = p.legs.front().cloned() {
                let here = self.position(p.id);
                let far = flat(here, to);
                if far > 1.0 {
                    p.ahead = [(to[0] - here[0]) / far, (to[2] - here[2]) / far];
                }
                for (i, &id) in men.iter().enumerate() {
                    self.send(id, self.on_ground(rank(to, p.ahead, i, men.len())));
                }
            }
        }
        p.legs.len() > 1
            || (p.legs.len() == 1 && done)
            || matches!(p.legs.front(), Some(Leg::Break(_)))
    }

    /// Una città passa a un altro giocatore, con tutti i suoi abitanti; i suoi soldati lasciano
    /// le armi. La città principale di chi gioca per ora non si può perdere.
    fn conquer(&mut self, town: u32, side: u32) {
        self.army.taking.remove(&town);
        if self.player_town == Some(town) {
            return;
        }
        let all = self.army.platoons.iter();
        let all = all.filter(|p| p.town == Some(town)).map(|p| p.id);
        all.collect::<Vec<_>>()
            .into_iter()
            .for_each(|id| self.disband(id));
        let before = self.side(Some(town));
        self.owners.insert(town, side);
        self.army.stormed.insert(town);
        self.army.captured.insert(town, (self.clock, before));
        if let Some(flag) = self.leaving(town) {
            self.turn_away(flag);
        }
    }

    /// A isola vinta le città nemiche rimaste si arrendono, senza contare come prese con la forza.
    pub(crate) fn surrender(&mut self, side: u32) {
        let all = self.owners.iter().filter(|(_, &o)| o == ENEMY && o != side);
        let all: Vec<u32> = all.map(|(&n, _)| n).collect();
        for town in all {
            let men = self.army.platoons.iter();
            let men = men.filter(|p| p.town == Some(town)).map(|p| p.id);
            let men: Vec<u32> = men.collect();
            men.into_iter().for_each(|id| self.disband(id));
            self.army.taking.remove(&town);
            self.owners.insert(town, side);
        }
    }

    /// Attacca subito una città o un plotone, lasciando perdere il resto. Gli script lo ripetono
    /// di continuo: chi lo sta già facendo prosegue.
    pub(crate) fn assault(&mut self, id: u32, target: u32) {
        let town = self.things.get(&target);
        let town = town.is_some_and(|t| t.kind == thing::TOWN);
        let order = self.order_for(if town { TAKE } else { ATTACK[0] }, target);
        let same = |o: &Order| match (o, &order) {
            (Order::Take(a, ..), Some(Order::Take(b, ..)))
            | (Order::Fight(a, _), Some(Order::Fight(b, _))) => a == b,
            _ => false,
        };
        let front = self.platoon(id).and_then(|p| p.orders.front());
        if order.is_some() && !front.is_some_and(same) {
            self.enqueue(id, None);
            self.enqueue(id, order);
        }
    }

    pub(crate) fn recruiting(&self, id: u32) -> bool {
        let town = self.number(id);
        let mut all = self.army.platoons.iter();
        all.any(|p| (p.id == id || (town.is_some() && p.town == town)) && !p.unarmed.is_empty())
    }

    pub(crate) fn under_takeover(&self, town: u32, side: u32) -> bool {
        self.army.taking.get(&town).is_some_and(|t| t.1 == side)
    }

    /// Chi sta prendendo una città.
    pub(crate) fn captor(&self, town: u32) -> Option<u32> {
        self.army.taking.get(&town).map(|t| t.1)
    }

    /// Quando è stata presa una città, e di chi era prima.
    pub(crate) fn capture(&self, town: u32) -> Option<(f32, u32)> {
        self.army.captured.get(&town).copied()
    }

    pub(crate) fn platoons_of(&self, side: u32) -> usize {
        let all = self.army.platoons.iter();
        all.filter(|p| self.flock_side(p) == side).count()
    }

    pub(crate) fn platoon_in(&self, town: u32) -> Option<u32> {
        let mut all = self.army.platoons.iter();
        all.find(|p| p.town == Some(town)).map(|p| p.id)
    }

    pub(crate) fn platoon_near(&self, side: u32, at: Vec3, reach: f32) -> Option<u32> {
        let all = self.army.platoons.iter();
        all.filter(|p| self.flock_side(p) == side)
            .map(|p| (flat(self.position(p.id), at), p.id))
            .filter(|(d, _)| *d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    pub(crate) fn men_of(&self, id: u32) -> &[u32] {
        self.platoon(id).map_or(&[], |p| &p.men)
    }

    pub(crate) fn orders_of(&self, id: u32) -> usize {
        self.platoon(id).map_or(0, |p| p.orders.len())
    }

    /// Vero se il plotone sta eseguendo quell'azione su quell'oggetto.
    pub(crate) fn acts_on(&self, id: u32, action: u32, target: u32) -> bool {
        let order = self.platoon(id).and_then(|p| p.orders.front());
        let town = self.things.get(&target).and_then(|t| t.town);
        match order {
            Some(Order::Take(number, ..)) => action == TAKE && Some(*number) == town,
            Some(Order::Fight(foe, _)) => ATTACK.contains(&action) && *foe == target,
            _ => false,
        }
    }

    /// Vero se il primo ordine è andare in un certo posto.
    pub(crate) fn goes_to(&self, id: u32, at: Vec3) -> bool {
        let order = self.platoon(id).and_then(|p| p.orders.front());
        matches!(order, Some(Order::Go(to)) if flat(*to, at) < 1.0)
    }

    pub(crate) fn enqueue(&mut self, id: u32, order: Option<Order>) {
        if let Some(p) = self.army.platoons.iter_mut().find(|p| p.id == id) {
            match order {
                Some(order) if p.orders.len() < QUEUE => p.orders.push_back(order),
                Some(_) => {}
                None => {
                    p.orders.clear();
                    p.marching = None;
                }
            }
        }
    }

    /// L'ordine di fare qualcosa con un oggetto: conquistare una città, o raggiungerlo.
    pub(crate) fn order_for(&self, action: u32, target: u32) -> Option<Order> {
        let t = self.things.get(&target)?;
        Some(match t.town {
            Some(town) if action == TAKE => Order::Take(town, t.position, Some(target)),
            _ if ATTACK.contains(&action) => {
                let platoon = if matches!(t.kind, thing::PLATOON | thing::ENGINE) {
                    Some(target)
                } else {
                    t.platoon
                };
                platoon.map_or(Order::Go(t.position), |p| Order::Fight(p, t.position))
            }
            _ => Order::Go(t.position),
        })
    }

    /// Vero se cammina, lui o qualcuno del plotone.
    pub(crate) fn moving(&self, id: u32) -> bool {
        let walks = |id: &u32| self.things.get(id).is_some_and(|t| t.walk.is_some());
        walks(&id) || self.men_of(id).iter().any(walks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_huge_platoon_is_as_wide_as_it_is_deep() {
        let place = |i, men| rank([0.0; 3], [0.0, 1.0], i, men);
        let deep = |men: usize| place(0, men)[2] - place(men - 1, men)[2];
        assert!((deep(20) / GAP - 3.0).abs() < 0.01);
        assert!((deep(400) / GAP - 19.0).abs() < 0.01);
        assert!(((place(19, 400)[0] - place(0, 400)[0]).abs() / GAP - 19.0).abs() < 0.01);
    }
}
