//! I combattimenti fra plotoni e i plotoni creati dagli script.
//!
//! Attacco, difesa, salute, portata ed esperienza vengono da `GameBalanceArmy.txt`, con le colonne
//! riconosciute dai valori. Ritmo dei colpi e danni sono scelti a occhio.

use crate::{
    army::{rank, Order, Platoon, MARCH, PLAYER},
    siege, thing,
    town::flat,
    Act, Thing, Vec3, World,
};
use bw2_script::vm::Value;
use std::collections::{HashMap, HashSet, VecDeque};

/// Il nemico, e chi non ha una città: predoni e morti viventi.
pub(crate) const ENEMY: u32 = 1;
/// Righe della tabella per ogni popolo: dieci livelli da mischia e dieci da arciere.
const RANKS: usize = 20;
pub(crate) const LEVELS: usize = 10;
/// Righe dopo quelle dei popoli.
const SKELETON: usize = 100;
/// Salute tolta da un colpo a segno, e secondi fra un colpo e l'altro.
const BLOW: f32 = 8.0;
const PAUSE: f32 = 1.8;
const RELOAD: f32 = 3.5;
/// Da quanto vicino si colpisce con la spada.
const REACH: f32 = 1.8;
/// Velocità di una freccia, e secondi per tendere l'arco.
const ARROW: f32 = 30.0;
const LOOSE: f32 = 0.6;
/// Gli arcieri si fermano un po' prima della portata massima.
const SHOOT: f32 = 0.8;
/// Un nemico che si allontana più di così, rispetto a quanto lontano lo si nota, è perso.
const CHASE: f32 = 1.6;
/// Quanto vicino al Centro arrivano i nemici prima che chi difende la città accorra.
const ALARM: f32 = 80.0;
/// Secondi per cadere, e per cui il corpo resta a terra.
const FALL: f32 = 1.5;
const LIE: f32 = 40.0;
/// Secondi in cui chi ha ricevuto un ordine lascia perdere i nemici, per potersi ritirare.
pub(crate) const HEED: f32 = 8.0;
const TOWN: Vec3 = [0.0, 0.0, 12.0];

/// Un tipo di soldato, a un certo livello.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Soldier {
    pub attack: f32,
    pub defence: f32,
    pub health: f32,
    /// Portata delle frecce; zero per chi combatte in mischia.
    pub range: f32,
    /// Da quanto lontano nota i nemici.
    pub sight: f32,
    /// Nemici da uccidere per salire di livello.
    pub next: f32,
}

/// Senza tabelle si combatte ad armi pari.
const PLAIN: Soldier = Soldier {
    attack: 0.5,
    defence: 0.5,
    health: 40.0,
    range: 0.0,
    sight: 22.5,
    next: 5.0,
};

/// Aspetto dei soldati: corpo, arma e bandiera.
pub(crate) struct Look {
    pub body: &'static str,
    pub arm: &'static str,
    pub banner: &'static str,
}

pub(crate) fn look(kind: usize) -> Look {
    let [body, arm, banner] = match (kind / RANKS, kind % RANKS >= LEVELS) {
        (0, false) => ["s_aztecwarriord", "m_aztecclubb", "m_banneraztecmelee"],
        (0, true) => ["s_aztecarcherd", "m_aztecbowc", "m_banneraztecranged"],
        (1, false) => [
            "s_japanwarriord",
            "m_japaneseswordb",
            "m_bannerjapanesemelee",
        ],
        (1, true) => ["s_japanarcherc", "m_japanesebowa", "m_bannerjapaneseranged"],
        (4, false) => ["s_norsewarriore", "m_norseaxeb", "m_bannernorsemelee"],
        (4, true) => ["s_norsearcherd", "m_norsebowc", "m_bannernorseranged"],
        // Gli Egizi non hanno soldati propri nei file.
        (2 | 3, true) => ["s_greekarcherd", "m_greekbowc", "m_bannergreekranged"],
        (2 | 3, false) => ["s_greekwarriord", "m_greekswordb", "m_bannergreekmelee"],
        _ if kind == SKELETON => ["s_ghostwarriora", "m_greekswordb", "m_bannergeneric"],
        _ => ["s_norsewarriore", "m_norseaxeb", "m_bannergeneric"],
    };
    Look { body, arm, banner }
}

/// Un soldato pronto a combattere, com'è all'inizio del momento.
struct Post {
    id: u32,
    side: u32,
    at: Vec3,
    men: Vec<u32>,
    kind: usize,
    foe: Option<u32>,
}

impl World {
    /// Da che parte sta un plotone.
    pub(crate) fn flock_side(&self, p: &Platoon) -> u32 {
        p.owner.unwrap_or_else(|| self.side(p.town))
    }

    /// Gli script tengono da parte i plotoni finché non servono.
    pub(crate) fn away(&self, id: u32) -> bool {
        self.things.get(&id).is_none_or(|t| t.limbo)
    }

    /// Gli uomini e la bandiera di un plotone, che ne seguono la sorte.
    pub(crate) fn members(&self, id: u32) -> Vec<u32> {
        self.platoon(id).map_or(Vec::new(), |p| {
            p.men.iter().copied().chain([p.flag]).collect()
        })
    }

    /// Uno script affida un plotone a un giocatore.
    pub(crate) fn hand_over(&mut self, id: u32, side: u32) {
        if let Some(p) = self.army.platoons.iter_mut().find(|p| p.id == id) {
            p.owner = Some(side);
        }
    }

    /// Un plotone cancellato dagli script sparisce con tutti i suoi uomini.
    pub(crate) fn dismiss(&mut self, id: u32) {
        let all = self.members(id);
        self.army.platoons.retain(|p| p.id != id);
        if all.last().copied() == self.army.banner {
            self.army.banner = None;
        }
        all.into_iter().for_each(|id| self.remove(id));
    }

    pub(crate) fn soldier(&self, kind: usize) -> Soldier {
        self.soldiers.get(kind).copied().unwrap_or(PLAIN)
    }

    /// Da che parte sta chi appartiene a una città, o a nessuna.
    pub(crate) fn side(&self, town: Option<u32>) -> u32 {
        match town {
            Some(_) if self.ours(town) => PLAYER,
            Some(n) => self.owners.get(&n).copied().unwrap_or(crate::army::NEUTRAL),
            None => ENEMY,
        }
    }

    /// Riga della tabella per i soldati di una città: 0–9 mischia, 10–19 arcieri.
    pub(crate) fn kind_in(&self, town: u32, rank: u32) -> usize {
        const GREEK: u32 = 3;
        let tribe = self.tribes.get(&town).copied().unwrap_or(GREEK);
        tribe as usize * RANKS + (rank as usize).min(RANKS - 1)
    }

    pub(crate) fn level(&self, id: u32) -> usize {
        self.platoon(id).map_or(0, |p| p.kind % LEVELS)
    }

    pub(crate) fn fighting(&self, id: u32) -> bool {
        self.platoon(id).is_some_and(|p| p.foe.is_some())
    }

    /// Riassunto dei plotoni per chi prova il gioco: giocatore, uomini, posto e ordini in coda.
    pub fn roll_call(&self) -> Vec<(u32, usize, Vec3, usize)> {
        let all = self.army.platoons.iter();
        all.map(|p| {
            let at = self.position(p.id);
            (self.flock_side(p), p.men.len(), at, p.orders.len())
        })
        .collect()
    }

    /// Bandiere dei plotoni di chi gioca.
    pub fn banners(&self) -> impl Iterator<Item = u32> + '_ {
        let all = self.army.platoons.iter();
        all.filter(|p| self.flock_side(p) == PLAYER).map(|p| p.flag)
    }

    /// Frecce in volo: dove sono e in che direzione vanno.
    pub fn arrows(&self) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
        let flying = self.army.arrows.iter().filter(|a| self.clock >= a.2);
        flying.map(|&(a, b, since)| {
            let long = flat(a, b).max(0.1);
            let part = ((self.clock - since) * ARROW / long).min(1.0);
            let mut at: Vec3 = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part);
            // Una parabola, più alta quanto più lontano è il bersaglio.
            at[1] += long * 0.6 * part * (1.0 - part);
            let rise = (b[1] - a[1]) / long + 0.6 * (1.0 - 2.0 * part);
            (at, [(b[0] - a[0]) / long, rise, (b[2] - a[2]) / long])
        })
    }

    /// Soldati di un giocatore.
    pub(crate) fn warriors(&self, side: u32) -> usize {
        let all = self.army.platoons.iter();
        let mine = all.filter(|p| self.flock_side(p) == side);
        mine.map(|p| p.men.len()).sum()
    }

    /// Un plotone già pronto, che non viene da nessuna città.
    pub(crate) fn create_platoon(&mut self, kind: usize, at: Vec3, size: usize) -> Value {
        let id = self.new_id();
        self.things
            .insert(id.bits, Thing::new(thing::PLATOON, kind as u32, at));
        let men: Vec<u32> = (0..size)
            .map(|i| {
                let place = self.on_ground(rank(at, [0.0, 1.0], i, size));
                let man = self.new_id().bits;
                let mut t = Thing::new(thing::VILLAGER, 0, place);
                t.platoon = Some(id.bits);
                self.things.insert(man, t);
                self.dress(man, kind);
                man
            })
            .collect();
        self.muster(id.bits, None, kind, men, HashSet::new(), at);
        id
    }

    /// Schiera un plotone già pronto, per cominciare da metà partita: quelli che non sono di un
    /// popolo sono nemici, gli altri di chi gioca.
    pub fn station(&mut self, kind: usize, [x, z]: [f32; 2], size: usize) {
        let at = self.on_ground([x, 0.0, z]);
        let id = self.create_platoon(kind, at, size).bits;
        if let Some(town) = self.player_town.filter(|_| kind < SKELETON) {
            self.enlist(id, town);
        }
    }

    /// Mette in piedi un plotone con la sua bandiera.
    pub(crate) fn muster(
        &mut self,
        id: u32,
        town: Option<u32>,
        kind: usize,
        men: Vec<u32>,
        unarmed: HashSet<u32>,
        door: Vec3,
    ) {
        let flag = self.raise_flag(self.position(id), town, look(kind).banner);
        self.army.platoons.push(Platoon {
            id,
            flag,
            town,
            owner: None,
            kind,
            men,
            unarmed,
            door,
            orders: VecDeque::new(),
            ahead: [0.0, 1.0],
            marching: None,
            legs: VecDeque::new(),
            kills: 0,
            foe: None,
            duels: HashMap::new(),
            wary: true,
            spares: false,
            guards: None,
            heed: 0.0,
        });
    }

    /// Veste e arma un soldato.
    pub(crate) fn dress(&mut self, id: u32, kind: usize) {
        let look = look(kind);
        if let Some(t) = self.things.get_mut(&id) {
            t.mesh = Some(look.body.into());
            t.gait = Some("a_p_meleecombat_soldier_march".into());
            t.tool = Some(look.arm);
            t.set_property(thing::SPEED, Value::float(MARCH), None);
        }
    }

    /// Affida un plotone a una città.
    pub(crate) fn enlist(&mut self, id: u32, town: u32) -> bool {
        let Some(p) = self.army.platoons.iter_mut().find(|p| p.id == id) else {
            return false;
        };
        (p.town, p.owner) = (Some(town), None);
        let all: Vec<u32> = p.men.iter().copied().chain([p.id, p.flag]).collect();
        for id in all {
            if let Some(t) = self.things.get_mut(&id) {
                t.town = Some(town);
                t.properties.remove(&thing::OWNER);
            }
        }
        true
    }

    /// I plotoni di una città passano a un'altra.
    pub(crate) fn transfer(&mut self, from: u32, to: u32) {
        let all = self.army.platoons.iter();
        let all = all.filter(|p| p.town == Some(from)).map(|p| p.id);
        for id in all.collect::<Vec<_>>() {
            self.enlist(id, to);
        }
    }

    /// Stacca degli uomini da un plotone e ne fa un altro, che aspetta ordini.
    pub(crate) fn split(&mut self, id: u32, count: usize) -> Option<Value> {
        let p = self.army.platoons.iter_mut().find(|p| p.id == id)?;
        // In tutti e due deve restare qualcuno.
        if count == 0 || count >= p.men.len() {
            return None;
        }
        let men = p.men.split_off(p.men.len() - count);
        let unarmed = men
            .iter()
            .copied()
            .filter(|m| p.unarmed.remove(m))
            .collect();
        p.duels.retain(|m, _| !men.contains(m));
        p.marching = None;
        let old = p.clone();
        let new = self.new_id();
        let at = self.position(men[0]);
        let mut thing = Thing::new(thing::PLATOON, old.kind as u32, at);
        thing.town = old.town;
        self.things.insert(new.bits, thing);
        for m in &men {
            if let Some(t) = self.things.get_mut(m) {
                t.platoon = Some(new.bits);
            }
        }
        self.muster(new.bits, old.town, old.kind, men, unarmed, old.door);
        if let Some(p) = self.army.platoons.last_mut() {
            (p.owner, p.ahead) = (old.owner, old.ahead);
            (p.wary, p.spares, p.guards) = (old.wary, old.spares, old.guards);
        }
        Some(new)
    }

    /// Adulti che una città può ancora arruolare.
    pub(crate) fn recruits(&self, town: u32) -> Vec<u32> {
        let free = |t: &Thing| {
            t.kind == thing::VILLAGER
                && t.town == Some(town)
                && t.sub_kind < 35
                && t.platoon.is_none()
                && !(t.scripted || t.carried || t.limbo || t.is_dead())
        };
        let all = self.things.iter().filter(|(_, t)| free(t));
        all.map(|(&id, _)| id).collect()
    }

    pub(crate) fn adults(&self, town: u32) -> usize {
        let lives = |t: &&Thing| {
            t.kind == thing::VILLAGER && t.town == Some(town) && t.sub_kind < 35 && !t.is_dead()
        };
        self.things.values().filter(lives).count()
    }

    /// Una città comandata dagli script arruola i suoi abitanti, senza spendere minerale.
    pub(crate) fn draft(&mut self, town: u32, rank: u32, size: usize) -> Option<Value> {
        let mut men = self.recruits(town);
        if size == 0 || men.len() < size {
            return None;
        }
        let centre = self.centre(town)?;
        let from = |id: &u32| flat(self.position(*id), centre);
        men.sort_by(|a, b| from(a).total_cmp(&from(b)));
        men.truncate(size);
        let door: Vec3 = std::array::from_fn(|i| centre[i] + TOWN[i]);
        let door = self.on_ground(door);
        let id = self.new_id();
        let mut platoon = Thing::new(thing::PLATOON, rank, door);
        platoon.town = Some(town);
        self.things.insert(id.bits, platoon);
        for &m in &men {
            if let Some(t) = self.things.get_mut(&m) {
                (t.trade, t.tool, t.platoon) = (None, None, Some(id.bits));
            }
            self.send(m, door);
        }
        let kind = self.kind_in(town, rank);
        let unarmed = men.iter().copied().collect();
        self.muster(id.bits, Some(town), kind, men, unarmed, door);
        self.enqueue(id.bits, Some(Order::Go(door)));
        Some(id)
    }

    /// Dove sta il Centro di una città.
    pub(crate) fn centre(&self, town: u32) -> Option<Vec3> {
        let known = self.things.values();
        let mut known = known.filter(|t| t.kind == thing::TOWN && t.town == Some(town));
        let wild = self.fixtures.iter();
        let mut wild = wild.filter(|f| f.kind == thing::TOWN && f.town == Some(town));
        let known = known.next().map(|t| t.position);
        known.or_else(|| wild.next().map(|f| f.position))
    }

    /// Plotone nemico più vicino a un punto.
    pub(crate) fn hostile_near(&self, side: u32, at: Vec3, reach: f32) -> Option<u32> {
        let all = self.army.platoons.iter();
        all.filter(|p| self.flock_side(p) != side)
            .map(|p| (flat(self.position(p.id), at), p.id))
            .filter(|(far, _)| *far <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// Chi vede un nemico lo affronta.
    pub(crate) fn battle(&mut self) {
        self.bury();
        let now = self.clock;
        self.army
            .arrows
            .retain(|(a, b, t)| (now - t) * ARROW < flat(*a, *b));
        let mut posts: Vec<Post> = self
            .army
            .platoons
            .iter()
            .filter(|p| !self.away(p.id))
            .map(|p| Post {
                id: p.id,
                side: self.flock_side(p),
                at: self.position(p.id),
                men: p.men.clone(),
                kind: p.kind,
                foe: p.foe,
            })
            .collect();
        // Anche una catapulta è un nemico da affrontare, ma si difende per conto suo.
        posts.extend(self.engine_posts().map(|(id, side)| Post {
            id,
            side,
            at: self.position(id),
            men: vec![id],
            kind: usize::MAX,
            foe: None,
        }));
        let mut platoons = std::mem::take(&mut self.army.platoons);
        for p in &mut platoons {
            let Some(me) = posts.iter().find(|me| me.id == p.id) else {
                p.foe = None;
                continue;
            };
            let before = p.foe;
            p.foe = self.choose(p, me, &posts);
            if p.foe.is_none() {
                if before.is_some() {
                    self.regroup(p, me.at);
                }
                continue;
            }
            if before.is_none() {
                // Chi stava andando altrove riprenderà dopo.
                p.marching = None;
            }
            let foe = posts.iter().find(|q| Some(q.id) == p.foe);
            foe.into_iter().for_each(|foe| self.duel(p, foe));
        }
        self.army.platoons = platoons;
        self.spread();
    }

    /// Nella mischia ci si fa largo, senza finire uno dentro l'altro.
    fn spread(&mut self) {
        const ROOM: f32 = 1.1;
        let busy = self.army.platoons.iter().filter(|p| p.foe.is_some());
        let men: Vec<(u32, Vec3)> = busy
            .flat_map(|p| p.men.iter())
            .filter_map(|id| Some((*id, self.things.get(id)?)))
            .filter(|(_, t)| !(t.is_dead() || t.carried))
            .map(|(id, t)| (id, t.position))
            .collect();
        for (i, &(id, at)) in men.iter().enumerate() {
            let (mut x, mut z) = (0.0, 0.0);
            for (j, &(_, other)) in men.iter().enumerate() {
                let far = flat(at, other);
                if i == j || far >= ROOM {
                    continue;
                }
                // Chi è nello stesso punto esatto parte in una direzione tutta sua.
                let (dx, dz) = if far > 0.01 {
                    ((at[0] - other[0]) / far, (at[2] - other[2]) / far)
                } else {
                    (i as f32 * 2.4).sin_cos()
                };
                (x, z) = (x + dx * (ROOM - far), z + dz * (ROOM - far));
            }
            if x != 0.0 || z != 0.0 {
                let to = self.on_ground([at[0] + x * 0.1, at[1], at[2] + z * 0.1]);
                if let Some(t) = self.things.get_mut(&id) {
                    t.position = to;
                }
            }
        }
    }

    fn choose(&self, p: &mut Platoon, me: &Post, posts: &[Post]) -> Option<u32> {
        // Chi si sta ritirando, o deve ancora armarsi, non combatte.
        if self.clock < p.heed || p.men.len() == p.unarmed.len() {
            return None;
        }
        let sight = self.soldier(p.kind).sight;
        let far = |q: &Post| flat(q.at, me.at);
        // Con la spada non si raggiunge chi sta dall'altra parte di un muro.
        let bows = self.soldier(p.kind).range > 0.0;
        let hostile = |q: &&Post| {
            q.side != me.side && !q.men.is_empty() && (bows || !self.walled(me.at, q.at, me.side))
        };
        let foes = || posts.iter().filter(hostile);
        if let Some(q) = foes().find(|q| Some(q.id) == p.foe && far(q) < sight * CHASE) {
            return Some(q.id);
        }
        let wanted = match p.orders.front() {
            Some(Order::Fight(id, _)) => Some(*id),
            _ => None,
        };
        if let Some(town) = p.guards.filter(|_| wanted.is_none()) {
            let centre = self.centre(town);
            let near = centre.and_then(|c| foes().find(|q| flat(q.at, c) < ALARM));
            if let Some(q) = near {
                p.orders.push_front(Order::Fight(q.id, q.at));
                p.marching = None;
            }
        }
        // Chi ha l'ordine di non reagire si difende soltanto.
        foes()
            .filter(|q| far(q) < sight.max(self.soldier(q.kind).range))
            .filter(|q| {
                let seeks = p.wary && !(p.spares && q.side == PLAYER);
                q.foe == Some(me.id) || (far(q) < sight && (seeks || wanted == Some(q.id)))
            })
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .map(|q| q.id)
    }

    /// Finito lo scontro ci si rimette in fila.
    fn regroup(&mut self, p: &mut Platoon, at: Vec3) {
        p.duels.clear();
        p.marching = None;
        for id in &p.men {
            if let Some(t) = self.things.get_mut(id) {
                (t.act, t.walk) = (None, None);
            }
        }
        if p.orders.is_empty() {
            p.orders.push_back(Order::Go(at));
        }
    }

    fn duel(&mut self, p: &mut Platoon, foe: &Post) {
        let me_side = self.flock_side(p);
        let me = self.soldier(p.kind);
        let other = self.soldier(foe.kind);
        let reach = REACH.max(me.range * SHOOT);
        let men = p.men.clone();
        for (i, id) in men.into_iter().enumerate() {
            let Some(t) = self.things.get(&id) else {
                continue;
            };
            if t.is_dead() || t.carried || p.unarmed.contains(&id) {
                continue;
            }
            let at = t.position;
            let lives = |id: &&u32| self.things.get(id).is_some_and(|t| !t.is_dead());
            let old = p.duels.get(&id).copied();
            let same = old.filter(|(to, _)| foe.men.contains(to) && lives(&to));
            let next = old.map_or(self.clock + i as f32 % 5.0 * 0.3, |o| o.1);
            let near = || {
                let far = |id: &u32| flat(self.position(*id), at);
                let all = foe.men.iter().filter(lives);
                all.min_by(|a, b| far(a).total_cmp(&far(b))).copied()
            };
            let Some(target) = same.map(|s| s.0).or_else(near) else {
                continue;
            };
            p.duels.insert(id, (target, next));
            let to = self.position(target);
            if flat(at, to) > reach {
                if self.walled(at, to, me_side) {
                    continue;
                }
                let going = self.things[&id].walk.as_ref().map(|w| w.to);
                if going.is_none_or(|w| flat(w, to) > 1.0) {
                    self.send(id, to);
                }
                continue;
            }
            let ready = self.clock >= next;
            if let Some(t) = self.things.get_mut(&id) {
                t.walk = None;
                t.face(to);
            }
            if !ready {
                continue;
            }
            let close = flat(at, to) <= REACH;
            let (clip, wait) = match (me.range > 0.0, i % 4) {
                (true, _) => ("bow_arrow_5_shot", RELOAD),
                (false, 0) => ("swing01", PAUSE),
                (false, 1) => ("stab01", PAUSE),
                (false, 2) => ("swing02", PAUSE),
                (false, _) => ("stab02", PAUSE),
            };
            if let Some(t) = self.things.get_mut(&id) {
                t.act = Some(Act {
                    clip: format!("a_p_meleecombat_{clip}"),
                    time: 0.0,
                    loops: 1.0,
                });
            }
            if me.range > 0.0 {
                let up = |[x, y, z]: Vec3| [x, y + 1.4, z];
                self.army.arrows.push((up(at), up(to), self.clock + LOOSE));
            }
            let late = self.random(0.0, 99.0) / 100.0 * 0.6;
            p.duels.insert(id, (target, self.clock + wait + late));
            if self.is_engine(target) {
                // Chi ci è addosso la rovina di continuo: vedi `assail`.
                if !close {
                    self.hurt(target, wait / siege::STURDY);
                }
                continue;
            }
            let chance = me.attack / (me.attack + other.defence).max(0.01);
            let hit = self.random(0.0, 999.0) < chance * 1000.0;
            // Una freccia pesa quanto un colpo di spada, ma parte da lontano.
            if hit && (close || me.range > 0.0) && self.hurt(target, BLOW / other.health) {
                self.fell(target);
                p.kills += 1;
                self.promote(p);
            }
        }
    }

    fn promote(&mut self, p: &mut Platoon) {
        let top = p.kind >= SKELETON || p.kind % LEVELS == LEVELS - 1;
        if !top && p.kills as f32 >= self.soldier(p.kind).next {
            p.kind += 1;
        }
    }

    /// Un soldato cade.
    pub(crate) fn fell(&mut self, id: u32) {
        self.army.fallen.push((id, self.clock));
        if let Some(t) = self.things.get_mut(&id) {
            t.platoon = None;
            t.act = Some(Act {
                clip: "a_p_meleecombat_meleedeath".into(),
                time: 0.0,
                loops: 1.0,
            });
        }
    }

    /// Chi è caduto resta a terra per un po', poi sparisce.
    fn bury(&mut self) {
        let now = self.clock;
        let gone = |(_, when): &(u32, f32)| now - when > LIE;
        for &(id, when) in &self.army.fallen {
            if let Some(t) = self.things.get_mut(&id).filter(|_| now - when > FALL) {
                if t.act.as_ref().is_none_or(|a| a.loops >= 0.0) {
                    t.act = Some(Act {
                        clip: "a_p_meleecombat_meleedead".into(),
                        time: 0.0,
                        loops: -1.0,
                    });
                }
            }
        }
        let old: Vec<u32> = self
            .army
            .fallen
            .iter()
            .filter(|f| gone(f))
            .map(|f| f.0)
            .collect();
        self.army.fallen.retain(|f| !gone(f));
        old.into_iter().for_each(|id| self.remove(id));
    }

    /// Manda un plotone lungo un percorso: 2 lo fa al contrario, per tornare.
    pub(crate) fn patrol(&mut self, id: u32, route: u32, way: u32) -> bool {
        let Some(mut points) = self.army.routes.get(&route).cloned() else {
            return false;
        };
        if way == 2 {
            points.reverse();
        }
        let known = self.platoon(id).is_some();
        for at in points {
            self.enqueue(id, Some(Order::Go(at)));
        }
        known
    }
}
