//! La mano divina: indica, afferra, posa e lancia.

use crate::{
    actors::Figure,
    body::{Body, Land},
    scene::Batch,
};
use bw2_world::World;
use glam::{Quat, Vec3};

const MODEL: &str = "m_handposed";
/// Velocità massima di un lancio.
const FASTEST: f32 = 50.0;
/// Più piano di così l'oggetto viene posato, non lanciato.
const GENTLE: f32 = 5.0;
/// Quanto resta sollevato da terra ciò che è in mano.
const LIFT: f32 = 1.2;
/// Scala della mano per unità di distanza: occupa sempre la stessa parte di schermo.
const SIZE: f32 = 0.000_32;
/// Punto fra le dita, nel modello: il polso è nell'origine.
const GRIP: Vec3 = Vec3::new(34.0, -240.0, -430.0);

const PERSON: (Vec3, Vec3) = (Vec3::new(-0.35, 0.0, -0.35), Vec3::new(0.35, 1.8, 0.35));

/// Oggetti dell'isola che si possono raccogliere, dello stesso modello.
struct Stock {
    model: String,
    bounds: (Vec3, Vec3),
    placed: Vec<[f32; 6]>,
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
    pub taken: Vec<Taken>,
}

fn kind(model: &str) -> Option<Kind> {
    if model.starts_with("m_tree") {
        Some(Kind::Tree)
    } else if model.starts_with("m_rock") {
        Some(Kind::Rock)
    } else {
        None
    }
}

/// Rotazione attorno alla verticale, dal coseno e dal seno usati per il disegno.
fn turned(cos: f32, sin: f32) -> Quat {
    Quat::from_rotation_y(-sin.atan2(cos))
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

/// Bersaglio trovabile: dove sta e quanto è grande.
type Place = (Vec3, Quat, Vec3);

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
            Stock {
                model: b.model.clone(),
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

    /// Prende ciò che sta sotto la mano; falso se non c'è niente da prendere.
    pub fn grab(&mut self, figures: &[Figure], world: Option<&mut World>, bounds: Bounds) -> bool {
        let over = self.over;
        let id = over.and_then(|t| self.thing(t));
        let mut allowed = None;
        if let (Some(id), Some(world)) = (id, world) {
            world.hand.click(id);
            allowed = world.things().get(&id).and_then(|t| t.pickable());
        }
        let index = match over {
            Some(Target::Stock(s, i)) => {
                let stock = &mut self.stock[s];
                let instance = stock.placed.swap_remove(i);
                let (position, rotation, half) = Self::stock_place(stock, &instance);
                let kind = kind(&stock.model).unwrap_or(Kind::Rock);
                self.taken.push((stock.model.clone(), instance));
                self.loose.push(Loose {
                    kind,
                    thing: None,
                    model: stock.model.clone(),
                    scale: instance[3],
                    centre: (stock.bounds.0 + stock.bounds.1) / 2.0,
                    body: Body {
                        floats: kind == Kind::Tree,
                        ..Body::new(position, rotation, half)
                    },
                    landing: None,
                    impact: 0.0,
                });
                self.loose.len() - 1
            }
            Some(Target::Loose(i)) if self.loose[i].thing.is_none() || allowed.is_some() => i,
            Some(Target::Thing(id)) => {
                let (Some(kind), Some(f)) = (allowed, figures.iter().find(|f| f.id == Some(id)))
                else {
                    return false;
                };
                let kind = match kind {
                    bw2_world::Pick::Person => Kind::Person,
                    bw2_world::Pick::Animal => Kind::Animal,
                    bw2_world::Pick::Object => Kind::Rock,
                };
                let (position, rotation, half) = thing_place(f, kind == Kind::Person, bounds);
                let (lo, hi) = thing_bounds(f, kind == Kind::Person, bounds);
                self.loose.push(Loose {
                    kind,
                    thing: Some(id),
                    model: f.model.clone(),
                    scale: f.scale,
                    centre: (lo + hi) / 2.0,
                    body: Body {
                        upright: matches!(kind, Kind::Person | Kind::Animal),
                        ..Body::new(position, rotation, half)
                    },
                    landing: None,
                    impact: 0.0,
                });
                self.loose.len() - 1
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
        if let Some((eye, direction)) = ray {
            self.point_at(dt, eye, direction, land, figures, bounds);
        }
        if let Some(w) = world.as_deref_mut() {
            w.hand.position = self.point.into();
            w.hand.over = self.over.and_then(|t| self.thing(t));
            w.hand.held = self.held.and_then(|i| self.loose[i].thing);
        }
        self.move_loose(dt, land, figures, world);
        figures.extend(self.figure.clone());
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
            self.over = self.find(eye, direction, reach, &things);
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
            let to = self.point + Vec3::Y * (reach + LIFT);
            l.body.position += (to - l.body.position) * (1.0 - (-14.0 * dt).exp());
            // Gli alberi si tengono per il tronco, il resto dall'alto.
            let grip = if l.kind == Kind::Tree { -0.6 } else { 0.8 };
            at = l.body.position + Vec3::Y * l.body.half.y * grip;
        }
        let scale = eye.distance(at) * SIZE;
        let away = Vec3::new(direction.x, 0.0, direction.z).normalize_or(Vec3::NEG_Z);
        self.figure = Some(Figure {
            model: MODEL.to_owned(),
            clip: String::new(),
            time: 0.0,
            position: (at - turned(-away.z, away.x) * GRIP * scale).into(),
            facing: [away.x, away.z],
            scale,
            id: None,
            person: false,
            tilt: Quat::IDENTITY,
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
            let alive = l.kind == Kind::Person;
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
                    world.carry(id, origin.into());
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
    bounds(&f.model).unwrap_or((Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, 1.0, 0.5)))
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

    const LAND: Land = Land {
        height: &|_, _| 0.0,
        water: -10.0,
    };
    const NONE: Bounds = &|_| None;

    fn hand(model: &str) -> Hand {
        let half = if model.starts_with("m_tree") {
            5.0
        } else {
            1.0
        };
        let mut hand = Hand::new(&[]);
        hand.stock.push(Stock {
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
            hand.advance(1.0 / 60.0, ray(to), &LAND, &mut figures, None, NONE);
        }
        figures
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
        hand.release(&LAND);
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
        hand.release(&LAND);
        assert!(hand.busy());
        let figures = step(&mut hand, Vec3::ZERO, 15.0);
        assert!(figures[0].position[0] > x + 5.0 && !hand.busy());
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
            }]
        };
        let mut hand = Hand::new(&[]);
        let step = |hand: &mut Hand, world: &mut World, to| {
            let mut all = figures(world);
            hand.advance(1.0 / 60.0, ray(to), &LAND, &mut all, Some(world), NONE);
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
        hand.release(&LAND);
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
    fn empty_ground_is_not_grabbed() {
        let mut hand = hand("m_rock_test");
        step(&mut hand, Vec3::new(20.0, 0.0, 0.0), 0.5);
        assert!(!hand.grab(&[], None, NONE) && hand.taken.is_empty());
    }
}
