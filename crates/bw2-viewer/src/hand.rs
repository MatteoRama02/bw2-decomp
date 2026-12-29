//! La mano divina: indica, afferra, posa e lancia.

use crate::{
    actors::Figure,
    body::{Body, Land},
    render::Renderer,
    scene::Batch,
    solids::turned,
};
use bw2_world::{Pick, World};
use glam::{Mat3, Quat, Vec3};

const MODEL: &str = "bhand";
/// Passaggio da un gesto all'altro, in secondi.
const CHANGE: f32 = 0.15;
/// Velocità massima di un lancio.
const FASTEST: f32 = 50.0;
/// Più piano di così l'oggetto viene posato, non lanciato.
const GENTLE: f32 = 5.0;
/// Quanto resta sollevato da terra ciò che è in mano.
const LIFT: f32 = 1.2;
/// Scala della mano per unità di distanza: occupa sempre la stessa parte di schermo.
const SIZE: f32 = 0.000_32;
/// Durata delle pose di presa: non sono movimenti, vanno dalla mano aperta al pugno.
const GRASP: f32 = 0.33;
/// Raggio dell'oggetto più grande che la mano può circondare, nelle misure del modello.
const SPAN: f32 = 170.0;

/// Un colpo più lento di così non sposta ciò che è fermo.
const KNOCK: f32 = 5.0;
/// A che altezza si impugna un albero, da terra alla cima.
const HOLD: f32 = 0.2;
/// Raggio del tronco rispetto alla chioma.
const TRUNK: f32 = 0.12;
/// Urto che comincia a ferire una persona, e quanto più forte è quello mortale.
const HURTS: f32 = 14.0;
const KILLS: f32 = 22.0;
/// Peso per velocità sopra cui un edificio si rovina.
const WRECKS: f32 = 3.0;

const PERSON: (Vec3, Vec3) = (Vec3::new(-0.35, 0.0, -0.35), Vec3::new(0.35, 1.8, 0.35));

/// Oggetti dell'isola che si possono raccogliere, dello stesso modello.
struct Stock {
    model: String,
    bounds: (Vec3, Vec3),
    trunk: Option<(Vec3, f32)>,
    placed: Vec<[f32; 6]>,
}

/// Dove si impugna un albero, nel modello, e quanto è spesso lì. Il tronco può essere storto e
/// la chioma sbilanciata: il centro dell'ingombro non basta.
fn trunk(
    triangles: impl Iterator<Item = [Vec3; 3]>,
    (lo, hi): (Vec3, Vec3),
) -> Option<(Vec3, f32)> {
    let y = lo.y + (hi.y - lo.y) * HOLD;
    let mut cut = Vec::new();
    for [a, b, c] in triangles {
        for (p, q) in [(a, b), (b, c), (c, a)] {
            if (p.y < y) != (q.y < y) {
                cut.push(p.lerp(q, (y - p.y) / (q.y - p.y)));
            }
        }
    }
    // Il valore centrale non si fa spostare dalle foglie che arrivano fin lì.
    let middle = |mut v: Vec<f32>| {
        v.sort_by(f32::total_cmp);
        v.get(v.len() / 2).copied()
    };
    let x = middle(cut.iter().map(|p| p.x).collect())?;
    let z = middle(cut.iter().map(|p| p.z).collect())?;
    let at = Vec3::new(x, y, z);
    Some((at, middle(cut.iter().map(|p| p.distance(at)).collect())?))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Tree,
    Rock,
    Person,
    Animal,
}

/// Un oggetto preso almeno una volta, che da allora si muove da solo.
struct Loose {
    kind: Kind,
    /// Oggetto degli script; gli altri appartengono solo all'isola.
    thing: Option<u32>,
    model: String,
    scale: f32,
    /// Centro del modello, a scala 1.
    centre: Vec3,
    /// Punto in cui si impugna rispetto al centro, e raggio, a scala 1.
    trunk: Option<(Vec3, f32)>,
    body: Body,
    /// Animazione d'atterraggio e secondi già trascorsi.
    landing: Option<(&'static str, f32, f32)>,
    impact: f32,
}

impl Loose {
    fn origin(&self) -> Vec3 {
        self.body.position - self.body.rotation * self.centre * self.scale
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Target {
    Stock(usize, usize),
    Loose(usize),
    Thing(u32),
}

/// Un oggetto da togliere da quelli fermi: modello e posizione.
pub type Taken = (String, [f32; 6]);

pub struct Hand {
    stock: Vec<Stock>,
    loose: Vec<Loose>,
    held: Option<usize>,
    over: Option<Target>,
    point: Vec3,
    velocity: Vec3,
    figure: Option<Figure>,
    clock: f32,
    /// Gesto in corso, da quando, e quello di prima con l'istante a cui era arrivato.
    gesture: (&'static str, f32),
    before: (&'static str, f32),
    /// Istante mostrato dell'animazione, e punto di presa nel modello.
    shown: f32,
    grip: Vec3,
    /// Gesto che va mostrato fino in fondo, e quando finisce.
    parting: Option<(&'static str, f32)>,
    /// Comando della telecamera in corso.
    pub steering: Option<u32>,
    /// Direzione del puntatore al fotogramma prima, e a che velocità gira.
    aim: Option<Vec3>,
    rush: f32,
    pub taken: Vec<Taken>,
}

fn kind(model: &str) -> Option<Kind> {
    const HEAVY: [&str; 4] = ["m_rock", "m_boulder", "m_orerock", "m_moai"];
    const PROPS: [&str; 7] = [
        "_barrel", "_pot0", "_urn", "_bench", "_barrow", "_cart", "_ladder",
    ];
    let prop = || model.contains("_tf_") && PROPS.iter().any(|p| model.contains(p));
    if model.starts_with("m_tree") {
        Some(Kind::Tree)
    } else if HEAVY.iter().any(|h| model.starts_with(h)) || prop() {
        Some(Kind::Rock)
    } else {
        None
    }
}

/// Un oggetto dell'isola preso dalla mano o dagli script va tolto da tutti gli altri elenchi.
pub fn exchange(hand: &mut Hand, world: Option<&mut World>, renderer: &mut Renderer) {
    for taken in &hand.taken {
        renderer.take(&taken.0, &taken.1);
    }
    let by_hand = std::mem::take(&mut hand.taken);
    if let Some(world) = world {
        by_hand.iter().for_each(|t| world.forget(t));
        for taken in world.taken() {
            renderer.take(&taken.0, &taken.1);
            hand.forget(&taken);
        }
    }
}

/// Punto fra le dita in ogni gesto, nel modello: le dita vanno verso y, il palmo guarda verso z.
/// Viene dalla posizione delle dita in quell'animazione. `open` dice quanto è aperta la presa.
fn grip(clip: &str, open: f32) -> Vec3 {
    let between = |closed: Vec3, wide: Vec3| closed.lerp(wide, open);
    match clip {
        "standard_can_pickup" => Vec3::new(-30.0, -200.0, -90.0),
        "standard_point" => Vec3::new(70.0, 540.0, 0.0),
        "standard_hold_above" => between(Vec3::new(10.0, 0.0, 40.0), Vec3::new(20.0, 0.0, 20.0)),
        "standard_hold_side" => {
            between(Vec3::new(5.0, 5.0, -70.0), Vec3::new(-40.0, -20.0, -150.0))
        }
        "standard_drop" => Vec3::new(120.0, 50.0, 230.0),
        "standard_plant" => Vec3::new(35.0, 10.0, -130.0),
        "individual_post_throw" => Vec3::new(-20.0, 150.0, -120.0),
        "camera_grip" => Vec3::new(-30.0, -180.0, 20.0),
        "camera_rotate" => Vec3::ZERO,
        _ => Vec3::new(-40.0, -150.0, 50.0),
    }
}

/// Vero per ciò che la mano può spostare.
pub fn movable(model: &str) -> bool {
    kind(model).is_some()
}

/// Distanza a cui un raggio entra nell'ellissoide inscritto in una scatola.
fn meets(from: Vec3, direction: Vec3, centre: Vec3, rotation: Quat, half: Vec3) -> Option<f32> {
    // Un po' di margine aiuta a prendere gli oggetti piccoli.
    let half = half * 1.1 + 0.15;
    let back = rotation.inverse();
    let (o, d) = (back * (from - centre) / half, back * direction / half);
    let (a, b, c) = (d.dot(d), o.dot(d), o.dot(o) - 1.0);
    let root = b * b - a * c;
    let t = (-b - root.max(0.0).sqrt()) / a;
    (root >= 0.0 && t > 0.0).then_some(t)
}

/// Direzione dal secondo corpo al primo e profondità, se si compenetrano.
fn overlap(a: &Body, b: &Body) -> Option<(Vec3, f32)> {
    // Dell'altro conta il punto più vicino sul suo asse più lungo: tronchi e persone sono alti.
    let longest = [Vec3::X, Vec3::Y, Vec3::Z]
        .into_iter()
        .max_by(|x, y| x.dot(b.half).total_cmp(&y.dot(b.half)))?;
    let axis = b.rotation * longest;
    let thick = b
        .half
        .min_element()
        .max(b.half.dot(Vec3::ONE - longest) / 2.0);
    let room = (longest.dot(b.half) - thick).max(0.0);
    let core = b.position + axis * (a.position - b.position).dot(axis).clamp(-room, room);
    let gap = a.position - core;
    let n = gap.normalize_or(Vec3::Y);
    let depth = a.extent(n) + thick - gap.length();
    (depth > 0.0).then_some((n, depth))
}

/// Bersaglio trovabile: dove sta e quanto è grande.
type Place = (Vec3, Quat, Vec3);

/// Le cose sottili si afferrano come se fossero grosse almeno così, in metà della misura.
const HANDY: f32 = 0.5;
/// Come cominciano i modelli di bandiere e pergamene, che vengono prima di ciò che hanno attorno.
const FIRST: [&str; 2] = ["m_banner", "m_scroll_"];

impl Hand {
    pub fn new(batches: &[Batch]) -> Self {
        let stock = batches.iter().filter(|b| kind(&b.model).is_some());
        let stock = stock.map(|b| {
            let used = b
                .parts
                .iter()
                .flat_map(|p| &b.indices[p.indices.start as usize..p.indices.end as usize]);
            let bounds = used
                .map(|&i| Vec3::from(b.vertices[usize::from(i)].position))
                .fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(p), h.max(p)));
            let corner = |i: &u16| Vec3::from(b.vertices[usize::from(*i)].position);
            let triangles = b.parts.iter().flat_map(|p| {
                let part = &b.indices[p.indices.start as usize..p.indices.end as usize];
                part.as_chunks::<3>()
                    .0
                    .iter()
                    .map(|t| t.each_ref().map(corner))
            });
            let tree = kind(&b.model) == Some(Kind::Tree);
            Stock {
                model: b.model.clone(),
                trunk: tree.then(|| trunk(triangles, bounds)).flatten(),
                bounds,
                placed: b.instances.clone(),
            }
        });
        Self {
            stock: stock.filter(|s| s.bounds.0.x <= s.bounds.1.x).collect(),
            loose: Vec::new(),
            held: None,
            over: None,
            point: Vec3::ZERO,
            velocity: Vec3::ZERO,
            figure: None,
            clock: 0.0,
            gesture: ("standard_wiggle", 0.0),
            before: ("standard_wiggle", 0.0),
            shown: 0.0,
            grip: Vec3::ZERO,
            parting: None,
            steering: None,
            aim: None,
            rush: 0.0,
            taken: Vec::new(),
        }
    }

    /// C'è qualcosa in mano o in movimento.
    pub fn busy(&self) -> bool {
        let moving = |l: &Loose| !l.body.asleep || l.landing.is_some();
        self.held.is_some() || self.loose.iter().any(moving)
    }

    fn stock_place(s: &Stock, i: &[f32; 6]) -> Place {
        let rotation = turned(i[4], i[5]);
        let (lo, hi) = s.bounds;
        let centre = Vec3::new(i[0], i[1], i[2]) + rotation * (lo + hi) / 2.0 * i[3];
        (centre, rotation, (hi - lo) / 2.0 * i[3])
    }

    /// Più vicino fra gli oggetti incontrati dal raggio, prima di `limit`.
    fn find(&self, from: Vec3, d: Vec3, limit: f32, things: &[(u32, Place)]) -> Option<Target> {
        let mut best = (limit, None);
        let mut test = |target, (centre, rotation, half): Place| {
            let half = half.max(Vec3::splat(HANDY));
            if let Some(t) = meets(from, d, centre, rotation, half).filter(|&t| t < best.0) {
                best = (t, Some(target));
            }
        };
        for (s, stock) in self.stock.iter().enumerate() {
            for (i, placed) in stock.placed.iter().enumerate() {
                test(Target::Stock(s, i), Self::stock_place(stock, placed));
            }
        }
        for (i, l) in self.loose.iter().enumerate() {
            if self.held != Some(i) {
                let place = (l.body.position, l.body.rotation, l.body.half);
                test(Target::Loose(i), place);
            }
        }
        for &(id, place) in things {
            if !self.loose.iter().any(|l| l.thing == Some(id)) {
                test(Target::Thing(id), place);
            }
        }
        best.1
    }

    /// Prende in mano una cosa appena nata, che non è ancora fra le figure.
    fn hold_new(&mut self, id: u32, world: &World, bounds: Bounds) {
        let Some(t) = world.things().get(&id) else {
            return;
        };
        let figure = Figure {
            model: t.mesh.clone().unwrap_or_default(),
            clip: String::new(),
            time: 0.0,
            position: t.position,
            facing: t.facing,
            scale: t.scale(),
            id: Some(id),
            person: false,
            tilt: Quat::IDENTITY,
            virtue: 0.0,
            rise: 1.0,
            tool: None,
            holder: None,
            fading: None,
        };
        self.held = Some(self.adopt(id, Pick::Object, &figure, bounds));
        self.velocity = Vec3::ZERO;
    }

    /// Ciò che la mano indicava può essere sparito, o aver cambiato posto nell'elenco.
    fn lose_sight(&mut self) {
        if matches!(self.over, Some(Target::Stock(..))) {
            self.over = None;
        }
    }

    /// Stacca un oggetto dell'isola: da ora si muove da solo.
    fn uproot(&mut self, s: usize, i: usize) -> usize {
        let stock = &mut self.stock[s];
        let instance = stock.placed.swap_remove(i);
        self.lose_sight();
        let stock = &self.stock[s];
        let (position, rotation, half) = Self::stock_place(stock, &instance);
        let kind = kind(&stock.model).unwrap_or(Kind::Rock);
        self.taken.push((stock.model.clone(), instance));
        self.loose.push(Loose {
            kind,
            thing: None,
            model: stock.model.clone(),
            scale: instance[3],
            centre: (stock.bounds.0 + stock.bounds.1) / 2.0,
            trunk: stock
                .trunk
                .map(|(at, radius)| (at - (stock.bounds.0 + stock.bounds.1) / 2.0, radius)),
            body: Body {
                floats: kind == Kind::Tree || stock.model.contains("_barrel"),
                ..Body::new(position, rotation, half)
            },
            landing: None,
            impact: 0.0,
        });
        self.loose.len() - 1
    }

    /// Prende in carico un oggetto degli script.
    fn adopt(&mut self, id: u32, pick: Pick, f: &Figure, bounds: Bounds) -> usize {
        let kind = match pick {
            Pick::Person => Kind::Person,
            Pick::Animal => Kind::Animal,
            Pick::Object => Kind::Rock,
            Pick::Tree => Kind::Tree,
        };
        let person = kind == Kind::Person;
        let (position, rotation, half) = thing_place(f, person, bounds);
        let (lo, hi) = thing_bounds(f, person, bounds);
        let stock = self.stock.iter().find(|s| s.model == f.model);
        let trunk = stock.and_then(|s| {
            let (at, radius) = s.trunk?;
            Some((at - (lo + hi) / 2.0, radius))
        });
        self.loose.push(Loose {
            kind,
            thing: Some(id),
            model: f.model.clone(),
            scale: f.scale,
            centre: (lo + hi) / 2.0,
            trunk,
            body: Body {
                upright: matches!(kind, Kind::Person | Kind::Animal),
                floats: kind == Kind::Tree,
                ..Body::new(position, rotation, half)
            },
            landing: None,
            impact: 0.0,
        });
        self.loose.len() - 1
    }

    /// Urti fra ciò che vola e il resto: altri oggetti mossi, alberi, rocce e persone.
    fn collide(&mut self, figures: &[Figure], mut world: Option<&mut World>, bounds: Bounds) {
        for i in 0..self.loose.len() {
            if self.held == Some(i) || self.loose[i].body.asleep {
                continue;
            }
            for j in 0..self.loose.len() {
                // Due corpi in volo si urtano una volta sola.
                let done = j < i && !self.loose[j].body.asleep;
                if i == j || self.held == Some(j) || done {
                    continue;
                }
                let target = self.loose[j].body.clone();
                if let Some((n, depth)) = overlap(&self.loose[i].body, &target) {
                    self.strike(i, j, n, depth);
                    self.meet(i, self.loose[j].thing, world.as_deref_mut());
                }
            }
            self.collide_stock(i);
            let Some(world) = world.as_deref_mut() else {
                continue;
            };
            for f in figures {
                let Some(id) =
                    f.id.filter(|&id| self.loose.iter().all(|l| l.thing != Some(id)))
                else {
                    continue;
                };
                let Some(thing) = world.things().get(&id) else {
                    continue;
                };
                // Gli animali piccoli non fermano niente, gli effetti e gli edifici non contano qui.
                let solid = matches!(thing.body(), Some(Pick::Person | Pick::Object));
                let pick = thing.pickable();
                let (position, rotation, half) = thing_place(f, f.person, bounds);
                let target = Body::new(position, rotation, half);
                let hit = overlap(&self.loose[i].body, &target).filter(|_| solid);
                let Some((n, depth)) = hit else { continue };
                let into = self.loose[i].body.velocity.dot(-n);
                self.meet(i, Some(id), Some(world));
                let heavy = f.person || self.loose[i].body.mass() * into > target.mass();
                if let Some(pick) = pick.filter(|_| into > KNOCK && heavy) {
                    let j = self.adopt(id, pick, f, bounds);
                    self.strike(i, j, n, depth);
                } else if !f.person {
                    let body = &mut self.loose[i].body;
                    body.position += n * depth * 0.5;
                    body.velocity += n * into.max(0.0) * 1.2;
                }
            }
        }
    }

    /// Gli script vogliono sapere che cosa ha toccato ciò che vola.
    fn meet(&self, i: usize, other: Option<u32>, world: Option<&mut World>) {
        if let (Some(id), Some(other), Some(world)) = (self.loose[i].thing, other, world) {
            world.touched(id, false, Some(other));
        }
    }

    /// Fa partire ciò che uno script ha appena lanciato.
    fn launch(&mut self, figures: &[Figure], world: &mut World, bounds: Bounds) {
        for (id, velocity) in world.launches() {
            let held = self.held.and_then(|i| self.loose[i].thing);
            let figure = figures.iter().find(|f| f.id == Some(id));
            let pick = world.things().get(&id).and_then(|t| t.body());
            let (Some(f), Some(pick)) = (figure, pick) else {
                continue;
            };
            if held == Some(id) {
                continue;
            }
            if pick == Pick::Object && bounds(&f.model).is_none() {
                // Il modello non è ancora caricato, e senza misure non si sa come cade.
                world.launch(id, velocity);
                continue;
            }
            let known = self.loose.iter().position(|l| l.thing == Some(id));
            let i = known.unwrap_or_else(|| self.adopt(id, pick, f, bounds));
            self.loose[i].landing = None;
            self.loose[i].body.throw(velocity.into());
        }
    }

    fn collide_stock(&mut self, i: usize) {
        let mut hits = Vec::new();
        let body = &self.loose[i].body;
        let reach = body.half.max_element();
        for (s, stock) in self.stock.iter().enumerate() {
            let (lo, hi) = stock.bounds;
            let size = (hi - lo).length();
            for (k, placed) in stock.placed.iter().enumerate() {
                let far = (placed[0] - body.position.x).hypot(placed[2] - body.position.z);
                if far > size * placed[3] + reach {
                    continue;
                }
                let (centre, rotation, mut half) = Self::stock_place(stock, placed);
                if kind(&stock.model) == Some(Kind::Tree) {
                    half *= Vec3::new(TRUNK, 1.0, TRUNK);
                }
                if let Some((n, depth)) = overlap(body, &Body::new(centre, rotation, half)) {
                    hits.push((s, k, n, depth));
                }
            }
        }
        // Dall'ultimo: sradicare sposta gli indici successivi.
        for (s, k, n, depth) in hits.into_iter().rev() {
            let into = self.loose[i].body.velocity.dot(-n);
            let (_, _, half) = Self::stock_place(&self.stock[s], &self.stock[s].placed[k]);
            let mut target = Body::new(Vec3::ZERO, Quat::IDENTITY, half);
            target.floats = kind(&self.stock[s].model) == Some(Kind::Tree);
            if into > KNOCK && self.loose[i].body.mass() * into > target.mass() * 2.0 {
                let j = self.uproot(s, k);
                self.strike(i, j, n, depth);
            } else {
                let body = &mut self.loose[i].body;
                body.position += n * depth * 0.5;
                body.velocity += n * into.max(0.0) * 1.2;
            }
        }
    }

    /// Scambia la spinta fra due corpi; `n` va dal secondo al primo.
    fn strike(&mut self, i: usize, j: usize, n: Vec3, depth: f32) {
        let (a, b) = (&self.loose[i].body, &self.loose[j].body);
        let (ma, mb) = (a.mass(), b.mass());
        let share = mb / (ma + mb);
        let into = (b.velocity - a.velocity).dot(n);
        self.loose[i].body.position += n * depth * share * 0.5;
        if into <= 0.0 {
            return;
        }
        self.loose[i].body.velocity += n * into * 1.2 * share;
        let hit = &mut self.loose[j];
        let push = hit.body.velocity - n * into * 1.2 * (1.0 - share);
        hit.impact = hit.impact.max(push.length());
        let shock = push.length();
        hit.landing = None;
        if hit.body.asleep && push.length() > 0.5 {
            // Chi viene travolto si alza un poco da terra.
            hit.body.throw(push + Vec3::Y * push.length() * 0.2);
            hit.body.shock = shock;
        } else if !hit.body.asleep {
            hit.body.velocity = push;
            hit.body.shock = hit.body.shock.max(shock);
        }
    }

    /// Uno script ha preso in carico un oggetto dell'isola.
    pub fn forget(&mut self, (model, instance): &Taken) {
        for s in self.stock.iter_mut().filter(|s| s.model == *model) {
            s.placed.retain(|p| p != instance);
        }
        self.lose_sight();
    }

    /// Prende ciò che sta sotto la mano, o dà un ordine alla creatura; falso se non c'è
    /// niente da prendere.
    pub fn grab(
        &mut self,
        figures: &[Figure],
        mut world: Option<&mut World>,
        bounds: Bounds,
    ) -> bool {
        let over = self.over;
        let id = over.and_then(|t| self.thing(t));
        if let Some(w) = world.as_deref_mut() {
            if w.hand.planning() {
                return w.start_building();
            }
            // Ciò che non si può sollevare, come un campo, lo riconosce il mondo.
            let still = || w.hand.over.filter(|_| over.is_none());
            let mut id = id.or_else(still);
            if id.is_none() {
                id = w.point_out(match over {
                    Some(Target::Stock(s, i)) => {
                        let [x, y, z, ..] = self.stock[s].placed[i];
                        [x, y, z]
                    }
                    _ => self.point.into(),
                });
            }
            if w.press(id) || (over.is_none() && w.sky.hold()) {
                return true;
            }
            if let Some(grain) = id.filter(|_| over.is_none()).and_then(|id| w.reap(id)) {
                self.hold_new(grain, w, bounds);
                return true;
            }
            // Un edificio sotto la mano non si solleva: ci si costruisce.
            let lifts = |id| w.things().get(&id).is_some_and(|t| t.pickable().is_some());
            let bare = match over {
                Some(Target::Thing(id)) => !lifts(id),
                _ => over.is_none(),
            };
            if bare && w.start_building() {
                return true;
            }
        }
        let mut allowed = None;
        if let (Some(id), Some(world)) = (id, world.as_deref()) {
            allowed = world.things().get(&id).and_then(|t| t.pickable());
        }
        let index = match over {
            Some(Target::Stock(s, i)) => {
                let index = self.uproot(s, i);
                let l = &mut self.loose[index];
                // Rocce comuni e oggetti qualunque non servono agli script.
                if let (Some(w), Some(taken)) = (world, self.taken.last()) {
                    if l.kind == Kind::Tree || l.model.starts_with("m_orerock") {
                        l.thing = Some(w.uprooted(taken));
                    }
                }
                index
            }
            Some(Target::Loose(i)) if self.loose[i].thing.is_none() || allowed.is_some() => i,
            Some(Target::Thing(id)) => {
                let figure = figures.iter().find(|f| f.id == Some(id));
                let (Some(pick), Some(f)) = (allowed, figure) else {
                    return false;
                };
                self.adopt(id, pick, f, bounds)
            }
            _ => return false,
        };
        let l = &mut self.loose[index];
        l.landing = None;
        l.body.asleep = true;
        if l.kind == Kind::Tree {
            // Un albero raccolto da terra torna dritto.
            let (axis, angle) =
                Quat::from_rotation_arc(l.body.rotation * Vec3::Y, Vec3::Y).to_axis_angle();
            l.body.rotation = Quat::from_axis_angle(axis, angle) * l.body.rotation;
        }
        self.held = Some(index);
        self.velocity = Vec3::ZERO;
        true
    }

    /// Lascia ciò che è in mano: con la mano ferma lo posa, in movimento lo lancia.
    pub fn release(&mut self, land: &Land) {
        let Some(l) = self.held.take().map(|i| &mut self.loose[i]) else {
            return;
        };
        let speed = self.velocity.length();
        l.impact = speed;
        let (clip, seconds) = match l.kind {
            _ if speed > GENTLE => ("individual_post_throw", 0.5),
            Kind::Tree => ("standard_plant", 1.1),
            _ => ("standard_drop", 0.5),
        };
        self.parting = Some((clip, self.clock + seconds));
        if speed > GENTLE {
            let arc = Vec3::Y * speed * 0.35;
            l.body
                .throw((self.velocity + arc).clamp_length_max(FASTEST));
        } else if l.kind == Kind::Tree {
            // Un albero posato con calma si ripianta.
            let base = l.origin();
            let ground = (land.height)(base.x, base.z);
            if ground > land.water {
                l.body.position.y += ground - base.y;
            } else {
                l.body.throw(Vec3::ZERO);
            }
        } else {
            l.body.throw(Vec3::ZERO);
        }
    }

    fn thing(&self, target: Target) -> Option<u32> {
        match target {
            Target::Stock(..) => None,
            Target::Loose(i) => self.loose[i].thing,
            Target::Thing(id) => Some(id),
        }
    }

    /// Muove mano e oggetti. `ray` parte dall'occhio verso il puntatore; senza raggio la mano
    /// sparisce, come nelle scene filmate.
    pub fn advance(
        &mut self,
        dt: f32,
        ray: Option<(Vec3, Vec3)>,
        land: &Land,
        figures: &mut Vec<Figure>,
        mut world: Option<&mut World>,
        bounds: Bounds,
    ) {
        self.clock += dt;
        self.figure = None;
        self.over = None;
        let emptied = world
            .as_mut()
            .is_some_and(|w| std::mem::take(&mut w.hand.emptied));
        if ray.is_none() || emptied {
            self.velocity = Vec3::ZERO;
            self.release(land);
        }
        if let Some(w) = world.as_deref_mut() {
            // Il cielo è ciò che resta quando non si incontra né terra né mare. Una volta preso,
            // la mano può anche uscirne.
            let sky = |(eye, d): &(Vec3, Vec3)| {
                w.sky.held() || (self.held.is_none() && land.hit(*eye, *d).is_none())
            };
            let at = ray.filter(sky).map(|(_, d)| d.x.atan2(d.z));
            w.sky.aim(at);
        }
        if let Some((eye, direction)) = ray {
            self.point_at(dt, eye, direction, land, figures, bounds);
            self.pet(dt, eye, direction, world.as_deref_mut());
            self.gesticulate(dt, world.as_deref());
        }
        if let Some(w) = world.as_deref_mut() {
            w.hand.position = self.point.into();
            let over = self.over.and_then(|t| self.thing(t));
            w.hand.over = match self.over {
                None => w.still_at(self.point.into()),
                _ => over,
            };
            w.hand.held = self.held.and_then(|i| self.loose[i].thing);
            let acting = self.held.is_some() || w.petting();
            w.hand.action = acting.then_some(bw2_world::ACT).or(self.steering);
        }
        if let Some(w) = world.as_deref_mut() {
            self.launch(figures, w, bounds);
        }
        self.collide(figures, world.as_deref_mut(), bounds);
        self.move_loose(dt, land, figures, world);
        figures.extend(self.figure.clone());
    }

    /// Sulla creatura la mano resta alla sua distanza, e conta quanto si muove in fretta.
    fn pet(&mut self, dt: f32, eye: Vec3, direction: Vec3, world: Option<&mut World>) {
        let moved = self
            .aim
            .replace(direction)
            .map_or(0.0, |d| d.distance(direction));
        if dt > 0.0 {
            self.rush += (moved / dt - self.rush) * (1.0 - (-15.0 * dt).exp());
        }
        let Some(w) = world.filter(|w| w.petting()) else {
            return;
        };
        let pet = w.pet().and_then(|id| w.things().get(&id));
        let Some(at) = pet.map(|t| Vec3::from(t.position)) else {
            return;
        };
        self.point = eye + direction * at.distance(eye);
        w.hand.position = self.point.into();
        if let Some(f) = &mut self.figure {
            f.position = self.point.into();
        }
        w.rub(self.rush, dt);
    }

    /// Sceglie il gesto secondo ciò che la mano sta facendo.
    fn gesticulate(&mut self, dt: f32, world: Option<&World>) {
        let pickable = |id| {
            let thing = world.and_then(|w| w.things().get(&id));
            thing.is_some_and(|t| t.pickable().is_some())
        };
        self.parting = self.parting.filter(|p| p.1 > self.clock);
        let held = self.held.map(|i| self.loose[i].kind);
        let steering = match self.steering {
            Some(bw2_world::MOVE) => Some("camera_grip"),
            Some(bw2_world::TURN) => Some("camera_rotate"),
            _ => None,
        };
        let petting = world.filter(|w| w.petting()).map(|w| {
            if w.hand.slapping() {
                "creature_punish_slap_forehand"
            } else {
                "creature_reward_scratch"
            }
        });
        let clip = match (held, self.parting, self.over) {
            _ if petting.is_some() => petting.unwrap_or_default(),
            (None, ..) if steering.is_some() => steering.unwrap_or_default(),
            (Some(Kind::Tree), ..) => "standard_hold_side",
            (Some(_), ..) => "standard_hold_above",
            (None, Some((clip, _)), _) => clip,
            (None, None, Some(target)) if self.thing(target).is_none_or(pickable) => {
                "standard_can_pickup"
            }
            (None, None, Some(_)) => "standard_point",
            (None, None, None) => "standard_wiggle",
        };
        if clip != self.gesture.0 {
            self.before = (self.gesture.0, self.shown);
            self.gesture = (clip, self.clock);
        }
        let mut time = self.clock - self.gesture.1;
        let age = time;
        let Some(f) = &mut self.figure else {
            return;
        };
        let mut open = 0.0;
        if let Some(l) = self.held.map(|i| &self.loose[i]) {
            let half = l.body.half;
            let radius = l.trunk.map_or(half.x.max(half.z), |t| t.1 * l.scale);
            open = (radius / (f.scale * SPAN)).clamp(0.0, 1.0);
            time = (1.0 - open) * GRASP;
        }
        self.grip += (grip(clip, open) - self.grip) * (1.0 - (-20.0 * dt).exp());
        let turn = turned(-f.facing[1], f.facing[0]);
        f.position = (Vec3::from(f.position) - turn * f.tilt * self.grip * f.scale).into();
        f.clip = format!("a_hand_n_{clip}");
        f.time = time;
        f.fading = (age < CHANGE).then(|| {
            let (clip, time) = self.before;
            (format!("a_hand_n_{clip}"), time, 1.0 - age / CHANGE)
        });
        self.shown = time;
    }

    fn point_at(
        &mut self,
        dt: f32,
        eye: Vec3,
        direction: Vec3,
        land: &Land,
        figures: &[Figure],
        bounds: Bounds,
    ) {
        let ground = land.hit(eye, direction);
        let reach = ground.map_or(f32::MAX, |g| g.distance(eye));
        let things: Vec<_> = figures
            .iter()
            .filter_map(|f| Some((f.id?, thing_place(f, f.person, bounds))))
            .collect();
        if self.held.is_none() {
            // Una bandiera in cima a un edificio sta dentro la sua scatola: viene prima lei.
            let first = |f: &&Figure| FIRST.iter().any(|m| f.model.starts_with(m));
            let flags = figures.iter().filter(first);
            let flags = flags.filter_map(|f| {
                let (centre, rotation, half) = thing_place(f, false, bounds);
                let half = half.max(Vec3::splat(HANDY));
                Some((meets(eye, direction, centre, rotation, half)?, f.id?))
            });
            let flag = flags.min_by(|a, b| a.0.total_cmp(&b.0));
            let flag = flag.filter(|(t, _)| *t < reach);
            self.over = match flag {
                Some((_, id)) => Some(Target::Thing(id)),
                None => self.find(eye, direction, reach, &things),
            };
        }
        // Verso il cielo la mano resta alla distanza che aveva.
        let last = self.point.distance(eye).clamp(10.0, 200.0);
        let to = ground.unwrap_or(eye + direction * last);
        let old = self.point;
        let follow = 1.0 - (-18.0 * dt).exp();
        self.point += (to - old) * follow;
        if dt > 0.0 {
            let now = (self.point - old) / dt;
            self.velocity += (now - self.velocity) * (1.0 - (-12.0 * dt).exp());
        }
        let mut at = self.point;
        if let Some(l) = self.held.map(|i| &mut self.loose[i]) {
            let reach = if l.kind == Kind::Rock {
                l.body.half.max_element()
            } else {
                l.body.half.y
            };
            // Sotto il puntatore va il punto in cui si impugna, non il centro della chioma.
            let hold = l.trunk.map(|t| l.body.rotation * t.0 * l.scale);
            let aside = hold.map_or(Vec3::ZERO, |h| Vec3::new(h.x, 0.0, h.z));
            let to = self.point - aside + Vec3::Y * (reach + LIFT);
            l.body.position += (to - l.body.position) * (1.0 - (-14.0 * dt).exp());
            // Gli alberi si tengono per il tronco, il resto dall'alto.
            let grip = match l.kind {
                Kind::Tree => -0.6,
                Kind::Rock => 1.0,
                _ => 0.8,
            };
            at = l.body.position + hold.unwrap_or(Vec3::Y * l.body.half.y * grip);
        }
        let scale = eye.distance(at) * SIZE;
        // Dita in avanti e palmo in giù.
        let flat = Quat::from_mat3(&Mat3::from_cols(Vec3::NEG_X, Vec3::NEG_Z, Vec3::NEG_Y));
        let away = Vec3::new(direction.x, 0.0, direction.z).normalize_or(Vec3::NEG_Z);
        self.figure = Some(Figure {
            model: MODEL.to_owned(),
            clip: String::new(),
            time: 0.0,
            position: at.into(),
            facing: [away.x, away.z],
            scale,
            id: None,
            person: false,
            tilt: flat,
            virtue: 0.0,
            rise: 1.0,
            tool: None,
            holder: None,
            fading: None,
        });
    }

    fn move_loose(
        &mut self,
        dt: f32,
        land: &Land,
        figures: &mut Vec<Figure>,
        mut world: Option<&mut World>,
    ) {
        let mut done = Vec::new();
        for (i, l) in self.loose.iter_mut().enumerate() {
            let held = self.held == Some(i);
            let flying = !held && !l.body.asleep;
            l.body.advance(dt, land);
            let mut alive = l.kind == Kind::Person;
            if let (Some(id), Some(world)) = (l.thing, world.as_deref_mut()) {
                let harm = (std::mem::take(&mut l.body.shock) - HURTS) / (KILLS - HURTS);
                if alive && !held && harm > 0.0 {
                    world.hurt(id, harm);
                }
                alive &= !world.things().get(&id).is_some_and(|t| t.is_dead());
                if flying {
                    world.touched(id, l.body.landed, None);
                }
            }
            if let (Some((at, speed)), Some(world)) = (l.body.rammed.take(), world.as_deref_mut()) {
                if !held && l.body.mass() * speed > WRECKS {
                    world.ram(at.into());
                }
            }
            if flying && l.body.asleep && alive {
                l.landing = Some(if l.impact > GENTLE {
                    ("a_p_landing_from_thrown", 0.0, 4.7)
                } else {
                    ("a_p_landed_from_feet", 0.0, 1.5)
                });
            }
            if let Some((_, time, length)) = &mut l.landing {
                *time += dt;
                if *time >= *length {
                    l.landing = None;
                }
            }
            let busy = held || !l.body.asleep || l.landing.is_some();
            let origin = l.origin();
            if let Some(id) = l.thing {
                let Some(world) = world.as_deref_mut() else {
                    continue;
                };
                // Chi si regge in piedi torna agli script; gli oggetti restano come sono caduti,
                // finché uno script non li sposta.
                let there = world.things().get(&id).map(|t| Vec3::from(t.position));
                let moved = there.is_none_or(|p| !busy && !flying && p.distance(origin) > 0.05);
                if moved || (!busy && l.body.upright) {
                    world.free(id);
                    done.push(i);
                    continue;
                }
                if busy || flying {
                    let speed = l.body.velocity.length();
                    let flying = !held && !l.body.asleep;
                    world.carry(id, origin.into(), flying.then_some(speed));
                    let up = (l.body.rotation * Vec3::Y).y.clamp(-1.0, 1.0);
                    if !l.body.upright {
                        world.tip(id, up.acos().to_degrees());
                    }
                } else {
                    world.free(id);
                }
            }
            let clip = match l.landing {
                _ if !alive => None,
                _ if held => Some(("a_p_alive_in_hand_loop", self.clock)),
                Some((clip, time, _)) => Some((clip, time)),
                None => Some(("a_p_thrown", self.clock)),
            };
            let figure = figures
                .iter_mut()
                .find(|f| l.thing.is_some() && f.id == l.thing);
            let figure = match (figure, l.thing) {
                (Some(f), _) => f,
                // Tolto dalla vista dallo script.
                (None, Some(_)) => continue,
                (None, None) => {
                    figures.push(Figure {
                        model: l.model.clone(),
                        clip: String::new(),
                        time: 0.0,
                        position: [0.0; 3],
                        facing: [0.0, -1.0],
                        scale: l.scale,
                        id: None,
                        person: false,
                        tilt: Quat::IDENTITY,
                        virtue: 0.0,
                        rise: 1.0,
                        tool: None,
                        holder: None,
                        fading: None,
                    });
                    let last = figures.len() - 1;
                    &mut figures[last]
                }
            };
            figure.position = origin.into();
            figure.facing = [0.0, -1.0];
            figure.tilt = l.body.rotation;
            if let Some((clip, time)) = clip {
                (figure.clip, figure.time) = (clip.to_owned(), time);
            }
        }
        // A ritroso, così gli indici restano validi.
        for i in done.into_iter().rev() {
            self.loose.remove(i);
            self.held = match self.held {
                Some(h) if h == i => None,
                Some(h) if h > i => Some(h - 1),
                h => h,
            };
            self.over = match self.over {
                Some(Target::Loose(o)) if o == i => None,
                Some(Target::Loose(o)) if o > i => Some(Target::Loose(o - 1)),
                o => o,
            };
        }
    }

    /// L'oggetto dell'isola più vicino a un punto: serve per le prove senza finestra.
    pub fn nearest(&self, x: f32, z: f32) -> Option<Vec3> {
        let places = self.stock.iter().flat_map(|s| {
            let place = |i| Self::stock_place(s, i).0;
            s.placed.iter().map(place)
        });
        let far = |p: &Vec3| (p.x - x).hypot(p.z - z);
        places.min_by(|a, b| far(a).total_cmp(&far(b)))
    }
}

/// Dimensioni di un modello, se è già caricato.
pub type Bounds<'a> = &'a dyn Fn(&str) -> Option<(Vec3, Vec3)>;

fn thing_bounds(f: &Figure, person: bool, bounds: Bounds) -> (Vec3, Vec3) {
    // A riposo le persone hanno le braccia aperte: meglio una sagoma stretta.
    if person {
        return PERSON;
    }
    let all = bounds(&f.model);
    // Lo stesso vale per le creature, che hanno le animazioni con il nome del modello davanti.
    if let (Some((lo, hi)), true) = (all, f.clip.contains('/')) {
        let wide = (hi.y - lo.y) * 0.22;
        return (Vec3::new(-wide, lo.y, -wide), Vec3::new(wide, hi.y, wide));
    }
    all.unwrap_or((Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, 1.0, 0.5)))
}

fn thing_place(f: &Figure, person: bool, bounds: Bounds) -> Place {
    let (lo, hi) = thing_bounds(f, person, bounds);
    let rotation = turned(-f.facing[1], f.facing[0]) * f.tilt;
    let centre = Vec3::from(f.position) + rotation * (lo + hi) / 2.0 * f.scale;
    (centre, rotation, (hi - lo) / 2.0 * f.scale)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solids::Solids;

    fn on_land<T>(f: impl FnOnce(&Land) -> T) -> T {
        f(&Land {
            height: &|_, _| 0.0,
            water: -10.0,
            solids: &Solids::default(),
        })
    }
    const NONE: Bounds = &|_| None;

    fn hand(model: &str) -> Hand {
        let half = if model.starts_with("m_tree") {
            5.0
        } else {
            1.0
        };
        let mut hand = Hand::new(&[]);
        hand.stock.push(Stock {
            trunk: None,
            model: model.into(),
            bounds: (Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, half * 2.0, 1.0)),
            placed: vec![
                [0.0, 0.0, 0.0, 1.0, 1.0, 0.0],
                [50.0, 0.0, 0.0, 1.0, 1.0, 0.0],
            ],
        });
        hand
    }

    fn ray(to: Vec3) -> Option<(Vec3, Vec3)> {
        let eye = Vec3::new(0.0, 30.0, 30.0);
        Some((eye, (to - eye).normalize()))
    }

    fn step(hand: &mut Hand, to: Vec3, seconds: f32) -> Vec<Figure> {
        let mut figures = Vec::new();
        for _ in 0..(seconds * 60.0) as u32 {
            figures.clear();
            on_land(|l| hand.advance(1.0 / 60.0, ray(to), l, &mut figures, None, NONE));
        }
        figures
    }

    #[test]
    fn a_tree_felled_under_the_hand_cannot_be_grabbed() {
        let mut hand = hand("m_tree");
        let last = Vec3::new(50.0, 3.0, 0.0);
        step(&mut hand, last, 0.1);
        assert!(matches!(hand.over, Some(Target::Stock(0, 1))));
        // Lo abbatte un abitante fra lo sguardo e il clic.
        let felled = ("m_tree".to_string(), hand.stock[0].placed[1]);
        hand.forget(&felled);
        assert!(!hand.grab(&[], None, NONE));
    }

    #[test]
    fn something_gone_from_the_world_cannot_be_grabbed() {
        let mut hand = hand("m_tree");
        let at = Vec3::new(20.0, 1.0, 0.0);
        let mut body = Body::new(at, Quat::IDENTITY, Vec3::ONE);
        body.asleep = true;
        hand.loose.push(Loose {
            trunk: None,
            kind: Kind::Rock,
            thing: Some(999),
            model: "m_rock_test".into(),
            scale: 1.0,
            centre: Vec3::ZERO,
            body,
            landing: None,
            impact: 0.0,
        });
        // Senza mondo resta dov'è, e la mano lo indica.
        step(&mut hand, at, 0.1);
        assert!(matches!(hand.over, Some(Target::Loose(0))));
        // Il mondo non lo conosce più: sparisce nello stesso passo in cui viene indicato.
        let mut world = World::new([0.0; 3], [1.0; 3]);
        let mut figures = Vec::new();
        on_land(|l| {
            let world = Some(&mut world);
            hand.advance(1.0 / 60.0, ray(at), l, &mut figures, world, NONE);
        });
        assert!(hand.loose.is_empty());
        assert!(!hand.grab(&[], None, NONE));
    }

    #[test]
    fn a_tree_is_held_by_its_trunk_even_when_it_leans() {
        // Tronco storto largo 0,4, che a un quinto dell'altezza sta a x = 1, più qualche foglia.
        let quad = |a: Vec3, b: Vec3, w: Vec3| [[a - w, a + w, b + w], [a - w, b + w, b - w]];
        let (foot, top) = (Vec3::ZERO, Vec3::new(5.0, 10.0, 0.0));
        let mut triangles = Vec::new();
        for _ in 0..3 {
            triangles.extend(quad(foot, top, Vec3::X * 0.2));
        }
        triangles.extend(quad(top, Vec3::new(9.0, 1.0, 0.0), Vec3::Z));
        let bounds = (Vec3::new(-4.0, 0.0, -1.0), Vec3::new(9.0, 10.0, 1.0));
        let (at, radius) = trunk(triangles.into_iter(), bounds).unwrap();
        assert!((at.x - 1.0).abs() < 0.25 && at.y == 2.0, "{at}");
        assert!(radius < 0.5, "{radius}");
        assert!(trunk(std::iter::empty(), bounds).is_none());
    }

    #[test]
    fn a_tree_is_picked_up_and_planted_elsewhere() {
        let mut hand = hand("m_tree_test");
        step(&mut hand, Vec3::Y, 0.5);
        assert!(hand.grab(&[], None, NONE) && hand.held.is_some());
        assert_eq!(hand.taken.len(), 1);
        let to = Vec3::new(10.0, 0.0, 5.0);
        let figures = step(&mut hand, to, 2.0);
        assert!(figures[0].position[1] > 0.5);
        on_land(|l| hand.release(l));
        let figures = step(&mut hand, to, 0.1);
        assert!(Vec3::from(figures[0].position).distance(to) < 0.2);
        assert!((figures[0].tilt * Vec3::Y).y > 0.99 && !hand.busy());
    }

    #[test]
    fn a_moving_hand_throws() {
        let mut hand = hand("m_rock_test");
        step(&mut hand, Vec3::Y, 0.5);
        assert!(hand.grab(&[], None, NONE));
        for i in 0..20 {
            step(&mut hand, Vec3::X * i as f32 * 0.5, 0.02);
        }
        let x = hand.point.x;
        on_land(|l| hand.release(l));
        assert!(hand.busy());
        let figures = step(&mut hand, Vec3::ZERO, 15.0);
        assert!(figures[0].position[0] > x + 5.0 && !hand.busy());
    }

    #[test]
    fn the_hand_shows_what_it_is_doing() {
        let mut hand = hand("m_rock_test");
        let clip = |hand: &mut Hand, to, dt| {
            let figures = step(hand, to, dt);
            let hand = figures.last().unwrap();
            (hand.clip.replace("a_hand_n_", ""), hand.time)
        };
        assert_eq!(clip(&mut hand, Vec3::Y, 0.5).0, "standard_can_pickup");
        assert!(hand.grab(&[], None, NONE));
        // Le pose di presa stanno ferme: contano solo le misure dell'oggetto.
        let first = clip(&mut hand, Vec3::ZERO, 0.5);
        assert_eq!(first.0, "standard_hold_above");
        assert!((0.0..=GRASP).contains(&first.1));
        assert_eq!(clip(&mut hand, Vec3::ZERO, 0.5).0, first.0);
        on_land(|l| hand.release(l));
        assert_eq!(clip(&mut hand, Vec3::X * 30.0, 0.02).0, "standard_drop");
        assert_eq!(clip(&mut hand, Vec3::X * 30.0, 1.0).0, "standard_wiggle");
    }

    #[test]
    fn a_person_is_thrown_lands_and_goes_back_to_the_scripts() {
        use bw2_script::vm::{Host, Stack, Value};
        let mut world = World::new([0.0; 3], [1.0; 3]);
        let create = (0..2000).find(|&i| bw2_script::native(i).is_some_and(|n| n.name == "CREATE"));
        let mut s = Stack::default();
        s.push(Value::int(4));
        s.push(Value::int(0));
        s.push_vector([0.0; 3]);
        world.call(create.unwrap(), &mut s);
        let id = s.pop().bits;
        let figures = |world: &World| {
            vec![Figure {
                model: "m_man".into(),
                clip: "idle".into(),
                time: 0.0,
                position: world.things()[&id].position,
                facing: [0.0, -1.0],
                scale: 1.0,
                id: Some(id),
                person: true,
                tilt: Quat::IDENTITY,
                virtue: 0.0,
                rise: 1.0,
                tool: None,
                holder: None,
                fading: None,
            }]
        };
        let mut hand = Hand::new(&[]);
        let step = |hand: &mut Hand, world: &mut World, to| {
            let mut all = figures(world);
            on_land(|l| hand.advance(1.0 / 60.0, ray(to), l, &mut all, Some(world), NONE));
            all[0].clip.clone()
        };
        let belly = Vec3::Y * 0.9;
        (0..30).for_each(|_| drop(step(&mut hand, &mut world, belly)));
        assert_eq!(world.hand.over, Some(id));
        assert!(hand.grab(&figures(&world), Some(&mut world), NONE));
        let mut to = belly;
        for _ in 0..15 {
            to.x += 0.5;
            assert_eq!(step(&mut hand, &mut world, to), "a_p_alive_in_hand_loop");
        }
        assert_eq!(world.hand.held, Some(id));
        on_land(|l| hand.release(l));
        assert_eq!(step(&mut hand, &mut world, to), "a_p_thrown");
        let mut seen = Vec::new();
        for _ in 0..1200 {
            let clip = step(&mut hand, &mut world, to);
            if seen.last() != Some(&clip) {
                seen.push(clip);
            }
        }
        assert_eq!(seen, ["a_p_thrown", "a_p_landing_from_thrown", "idle"]);
        let end = world.things()[&id].position;
        assert!(end[0] > 8.0 && end[1].abs() < 0.1, "{end:?}");
        assert!(!hand.busy() && hand.loose.is_empty());
    }

    #[test]
    fn a_heavy_hit_uproots_and_a_light_one_does_not() {
        for (size, falls) in [(2.0, true), (0.3, false)] {
            let mut hand = hand("m_tree_test");
            let start = Vec3::new(-8.0, 3.0, 0.0);
            let mut body = Body::new(start, Quat::IDENTITY, Vec3::splat(size));
            body.throw(Vec3::new(25.0, 2.0, 0.0));
            hand.loose.push(Loose {
                trunk: None,
                kind: Kind::Rock,
                thing: None,
                model: "m_rock_test".into(),
                scale: 1.0,
                centre: Vec3::ZERO,
                body,
                landing: None,
                impact: 0.0,
            });
            step(&mut hand, Vec3::Z * 20.0, 10.0);
            assert_eq!(hand.taken.len(), usize::from(falls), "{size}");
            assert!(falls || hand.loose[0].body.position.x < 0.5);
        }
    }

    #[test]
    fn empty_ground_is_not_grabbed() {
        let mut hand = hand("m_rock_test");
        step(&mut hand, Vec3::new(20.0, 0.0, 0.0), 0.5);
        assert!(!hand.grab(&[], None, NONE) && hand.taken.is_empty());
    }
}
