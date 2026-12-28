//! Effetti visivi: fuoco, fumo, scintille, fasci di luce.
//!
//! I nomi dei parametri sono quelli dei dati originali. Il loro significato è dedotto dai
//! nomi, dai valori e dalle texture: l'aspetto è vicino all'originale, non identico.

use bw2_formats::{
    effect::{Effects, Values},
    terrain::Terrain,
};
use bw2_world::Thing;
use glam::Vec3;
use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

/// Turni di gioco al secondo, con cui è espressa la durata di un effetto.
const TURNS: f32 = 10.0;
/// La dimensione di una particella è mezza diagonale: questo la porta a mezzo lato.
const HALF_SIDE: f32 = std::f32::consts::FRAC_1_SQRT_2;
/// Per non riempire la memoria se una scena esagera.
const MAX_PARTICLES: usize = 4000;

/// Come il disegno si orienta.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Facing {
    Screen,
    /// Steso a terra.
    Flat,
    /// Verticale, ma rivolto a chi guarda.
    Upright,
    /// Allungato in una direzione.
    Along(Vec3),
    /// Nastro la cui base segue una direzione.
    Strip(Vec3),
    /// Verticale, con la base in una direzione.
    Wall(Vec3),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blend {
    Over,
    Add,
    Darken,
}

/// Un rettangolo da disegnare.
#[derive(Debug, Clone)]
pub struct Sprite {
    pub texture: Rc<str>,
    pub centre: Vec3,
    /// Metà larghezza e metà altezza.
    pub half: [f32; 2],
    pub angle: f32,
    pub facing: Facing,
    /// Angolo in alto a sinistra e dimensioni, nella texture.
    pub uv: [f32; 4],
    pub colour: [f32; 4],
    pub blend: Blend,
}

/// Parametri numerici, che le sequenze possono interpolare.
const NAMES: [&str; 36] = [
    "red",
    "green",
    "blue",
    "alpha",
    "redend",
    "greenend",
    "blueend",
    "alphaend",
    "sizestart",
    "sizeend",
    "widthfactorstart",
    "widthfactorend",
    "heightfactorstart",
    "heightfactorend",
    "startposx",
    "startposy",
    "startposz",
    "mininitialverticalvelocity",
    "maxinitialverticalvelocity",
    "initialhorizontalvelocity",
    "lift",
    "multiplydamping",
    "atomtoarearatio",
    "desiredlife",
    "fadeinfraction",
    "fadeoutfraction",
    "rotationstartvariation",
    "rotationvelvariation",
    "sizevariation",
    "motionstrength",
    "width",
    "height",
    "dwidth",
    "dheight",
    "rotation",
    "drotation",
];

#[derive(Debug, Clone)]
struct Look {
    numbers: [f32; NAMES.len()],
    texture: Rc<str>,
    /// Zona della texture che contiene i riquadri, e riquadro al suo interno: da, a.
    border: [f32; 4],
    page: [f32; 4],
    frame_time: f32,
    blend: Option<Blend>,
    animation: u32,
    rotation_type: u32,
    motion: u32,
    projection: u32,
    spawn_amount: u32,
    linked: bool,
    fades: bool,
    /// Nasce in proporzione alla velocità di chi lo emette.
    by_speed: bool,
}

impl Look {
    fn new(v: &Values) -> Self {
        let or = |name: &str, default: f32| v.number(name).unwrap_or(default);
        let mut numbers = NAMES.map(|n| or(n, 0.0));
        for (value, name) in numbers.iter_mut().zip(NAMES) {
            if name == "multiplydamping" || name.contains("factor") {
                *value = or(name, 1.0);
            }
        }
        let area = |prefix: &str| {
            [
                ("ulower", 0.0),
                ("vlower", 0.0),
                ("uupper", 1.0),
                ("vupper", 1.0),
            ]
            .map(|(n, default)| or(&format!("{prefix}{n}"), default))
        };
        let kind = |name: &str| or(name, 0.0) as u32;
        Self {
            numbers,
            texture: v
                .text("texturefilename")
                .unwrap_or_default()
                .to_lowercase()
                .into(),
            border: area("border"),
            page: area(""),
            frame_time: or("frametime", 1.0),
            blend: match kind("blend") {
                0 => Some(Blend::Over),
                1 => Some(Blend::Add),
                2 => Some(Blend::Darken),
                // Le distorsioni dello sfondo non sono ancora disegnate.
                _ => None,
            },
            animation: kind("animationtype"),
            rotation_type: kind("rotationtype"),
            motion: kind("motiontype"),
            projection: kind("projection"),
            spawn_amount: or("spawnamount", 1.0) as u32,
            linked: kind("linktoparent") != 0,
            fades: or("fadealpha", 1.0) != 0.0,
            by_speed: or("atomtoareavfactor", 0.0) > 0.0,
        }
    }

    fn get(&self, name: &str) -> f32 {
        let at = NAMES.iter().position(|n| *n == name);
        at.map_or(0.0, |i| self.numbers[i])
    }

    fn mix(&self, other: &Self, t: f32) -> Self {
        let mut mixed = self.clone();
        for (a, b) in mixed.numbers.iter_mut().zip(other.numbers) {
            *a += (b - *a) * t;
        }
        mixed
    }

    /// Riquadro da mostrare dopo `age` secondi; `seed` sceglie quello di partenza.
    fn uv(&self, age: f32, seed: u32) -> [f32; 4] {
        let [bu, bv, bu2, bv2] = self.border;
        let [u, v, u2, v2] = self.page;
        let (w, h) = (u2 - u, v2 - v);
        let count = |size: f32| ((1.0 / size.abs().max(0.01)).round() as u32).max(1);
        let (columns, rows) = (count(w), count(h));
        let first = (v / h.max(0.01)).round() as u32 * columns + (u / w.max(0.01)).round() as u32;
        let step = (age / self.frame_time.max(0.01)) as u32;
        let (u, v) = match self.animation {
            0 => (u, v),
            kind => {
                let page = match kind {
                    1 => first + step,
                    2 => seed % 997 + step,
                    _ => seed % 997,
                } % (columns * rows);
                ((page % columns) as f32 * w, (page / columns) as f32 * h)
            }
        };
        let (bw, bh) = (bu2 - bu, bv2 - bv);
        [bu + u * bw, bv + v * bh, w * bw, h * bh]
    }
}

/// Colore dei dati, pensato per lo schermo, in luce lineare.
fn linear(v: f32) -> f32 {
    (v / 255.0).clamp(0.0, 1.0).powf(2.2)
}

/// Aspetti in successione: istante, da 0 a 1, e aspetto; `None` spegne.
#[derive(Debug, Clone)]
struct Keys {
    kind: u32,
    life: f32,
    list: Vec<(f32, Option<Look>)>,
}

impl Keys {
    fn new(effects: &Effects, v: &Values, sequence: bool) -> Self {
        if !sequence {
            let list = vec![(0.0, Some(Look::new(v)))];
            return Self {
                kind: 3,
                life: 1.0,
                list,
            };
        }
        const ORDER: [&str; 10] = [
            "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
            "tenth",
        ];
        let key = |name: &str| {
            let at = v.number(&format!("{name}fraction")).filter(|&f| f >= 0.0)?;
            let look = v
                .text(&format!("{name}filename"))
                .and_then(|f| effects.get(f));
            Some((at, look.map(Look::new)))
        };
        Self {
            kind: v.number("ktype").unwrap_or(2.0) as u32,
            life: v.number("totallife").unwrap_or(1.0).max(0.01),
            list: ORDER.iter().map_while(|n| key(n)).collect(),
        }
    }

    fn at(&self, age: f32, strength: f32) -> Option<Look> {
        let t = age / self.life;
        let t = match self.kind {
            0 | 1 => t.fract(),
            2 if t > 1.0 => return None,
            // Non segue il tempo ma l'intensità scelta dallo script.
            4 | 5 => strength.clamp(0.0, 1.0),
            _ => t.min(1.0),
        };
        let now = self.list.iter().rposition(|(at, _)| *at <= t)?;
        let (from, look) = &self.list[now];
        let look = look.as_ref()?;
        Some(match self.list.get(now + 1) {
            Some((to, Some(next))) => look.mix(next, (t - from) / (to - from).max(1e-6)),
            _ => look.clone(),
        })
    }
}

#[derive(Debug, Clone)]
struct Part {
    keys: Keys,
    /// Un rettangolo fisso invece di particelle.
    quad: bool,
    /// Nasce dalle particelle di un'altra parte.
    parent: Option<usize>,
    ribbon: Option<Ribbon>,
}

/// Nastro teso attorno a un cerchio.
#[derive(Debug, Clone)]
struct Ribbon {
    texture: Rc<str>,
    radius: f32,
    /// Quota minima sul terreno.
    lowest: f32,
    height: f32,
    colour: [f32; 4],
    /// Ripetizioni della texture per unità, e scorrimento al secondo.
    density: f32,
    speed: f32,
    /// Fascia della texture: inizio e altezza.
    band: [f32; 2],
}

impl Ribbon {
    /// `mesh` è il modello dai cui punti nasce: si conosce solo il cerchio di raggio 1.
    fn new(v: &Values, mesh: &Values) -> Option<Self> {
        if mesh.text("meshfilename") != Some("m_cylinder") {
            return None;
        }
        let n = |v: &Values, name| v.number(name).unwrap_or(0.0);
        let (middle, band) = (n(v, "vcentre"), n(v, "vdensity"));
        Some(Self {
            texture: v.text("texturefilename")?.to_lowercase().into(),
            radius: n(mesh, "scale.x"),
            lowest: n(mesh, "minheight"),
            height: n(v, "width"),
            colour: [
                linear(n(v, "red")),
                linear(n(v, "green")),
                linear(n(v, "blue")),
                n(v, "alpha") / 255.0,
            ],
            density: n(v, "udensity"),
            speed: n(v, "uscrollspeed"),
            band: [middle - band / 2.0, band],
        })
    }
}

/// Un effetto pronto da avviare.
#[derive(Debug, Clone)]
struct Recipe {
    parts: Vec<Part>,
    life: Option<f32>,
    /// Finisce di colpo, senza lasciare spegnere le particelle.
    hard: bool,
}

impl Recipe {
    fn new(effects: &Effects, name: &str) -> Option<Self> {
        let v = effects.get(name)?;
        let count = v.number("numberofdrawables").unwrap_or(0.0) as usize;
        let mut parts = Vec::new();
        for i in 0..count.min(64) {
            let file = v
                .text(&format!("drawable number {i} filename"))
                .unwrap_or_default();
            let parent = v.number(&format!("drawable number {i} spawns from -"));
            let drawable = effects.get(file);
            let kind = drawable.and_then(|d| d.number("drawabletype"));
            // 14 particelle, 15 rettangoli. Scie, nastri, modelli e luci: non ancora.
            let known = matches!(kind, Some(k) if k == 14.0 || k == 15.0);
            let keys = match drawable {
                Some(d) if known => Keys::new(effects, d, file.to_lowercase().ends_with(".vek")),
                _ => Keys {
                    kind: 3,
                    life: 1.0,
                    list: Vec::new(),
                },
            };
            parts.push(Part {
                keys,
                quad: kind == Some(15.0),
                ribbon: drawable.filter(|_| kind == Some(17.0)).and_then(|d| {
                    let mesh = v.text(&format!("drawable number {} filename", parent?))?;
                    Ribbon::new(d, effects.get(mesh)?)
                }),
                parent: parent.filter(|&p| p >= 0.0).map(|p| p as usize),
            });
        }
        let life = v.number("gameturnlife").filter(|&l| l >= 0.0);
        Some(Self {
            parts,
            life: life.map(|l| l / TURNS),
            hard: v.number("hardclose") == Some(1.0),
        })
    }
}

#[derive(Debug, Clone)]
struct Particle {
    part: usize,
    look: Rc<Look>,
    /// Rispetto all'effetto, se resta legata a esso.
    position: Vec3,
    velocity: Vec3,
    age: f32,
    angle: f32,
    spin: f32,
    size: f32,
    seed: u32,
}

#[derive(Debug, Clone)]
struct Playing {
    recipe: Rc<Recipe>,
    position: Vec3,
    scale: f32,
    strength: f32,
    tint: [f32; 4],
    age: f32,
    stopped: bool,
    /// Particelle maturate e non ancora nate, per parte; `None` prima della prima nascita.
    owed: Vec<Option<f32>>,
    particles: Vec<Particle>,
}

/// Numeri a caso ripetibili.
struct Dice(u32);

impl Dice {
    fn roll(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    /// Fra -1 e 1.
    fn swing(&mut self) -> f32 {
        (self.roll() >> 8) as f32 / (1 << 23) as f32 - 1.0
    }
}

pub struct Theatre {
    effects: Effects,
    recipes: HashMap<String, Option<Rc<Recipe>>>,
    playing: BTreeMap<u32, Playing>,
    dice: Dice,
    ground: Option<Rc<Terrain>>,
}

impl Theatre {
    pub fn new(effects: Effects, ground: Option<Rc<Terrain>>) -> Self {
        Self {
            ground,
            effects,
            recipes: HashMap::new(),
            playing: BTreeMap::new(),
            dice: Dice(0x1234_5677),
        }
    }

    pub fn advance(&mut self, dt: f32, things: &BTreeMap<u32, Thing>) {
        for (&id, t) in things {
            let Some(e) = &t.effect else { continue };
            if !self.playing.contains_key(&id) {
                let effects = &self.effects;
                let recipe = self.recipes.entry(e.name.clone()).or_insert_with(|| {
                    let recipe = Recipe::new(effects, &e.name);
                    if recipe.is_none() {
                        eprintln!("effetto assente: {}", e.name);
                    }
                    recipe.map(Rc::new)
                });
                let Some(recipe) = recipe.clone() else {
                    continue;
                };
                let new = Playing {
                    owed: vec![None; recipe.parts.len()],
                    recipe,
                    position: Vec3::ZERO,
                    scale: 1.0,
                    strength: e.strength,
                    tint: [1.0; 4],
                    age: 0.0,
                    stopped: false,
                    particles: Vec::new(),
                };
                self.playing.insert(id, new);
            }
            if let Some(p) = self.playing.get_mut(&id) {
                (p.position, p.scale, p.tint) = (t.position.into(), t.scale(), e.tint);
            }
        }
        for (id, p) in &mut self.playing {
            p.stopped |= !things.contains_key(id) || p.recipe.life.is_some_and(|l| p.age >= l);
            p.advance(dt, &mut self.dice);
        }
        self.playing.retain(|id, p| {
            let over = p.stopped && (p.particles.is_empty() || p.recipe.hard);
            // Finché l'oggetto esiste si ricorda che è già finito.
            !over || things.contains_key(id)
        });
    }

    pub fn sprites(&self) -> Vec<Sprite> {
        let mut out = Vec::new();
        for p in self.playing.values() {
            p.sprites(&mut out);
            p.ribbons(self.ground.as_deref(), &mut out);
        }
        out
    }
}

impl Playing {
    /// Punti da cui nasce una parte: l'effetto stesso o le particelle di un'altra parte.
    fn sources(&self, part: &Part) -> Vec<Vec3> {
        let Some(parent) = part.parent else {
            return vec![Vec3::ZERO];
        };
        let from = self.particles.iter().filter(|p| p.part == parent);
        from.map(|p| self.place(p) - self.position).collect()
    }

    fn ribbons(&self, ground: Option<&Terrain>, out: &mut Vec<Sprite>) {
        const SIDES: usize = 64;
        if self.stopped {
            return;
        }
        for r in self.recipe.parts.iter().filter_map(|p| p.ribbon.as_ref()) {
            let radius = r.radius * self.scale;
            let point = |i: usize| {
                let (sin, cos) = (i as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
                let mut p = self.position + Vec3::new(cos, 0.0, sin) * radius;
                if let Some(g) = ground {
                    p.y = p.y.max(g.elevation_at(p.x, p.z) + r.lowest);
                }
                p
            };
            // Un numero intero di ripetizioni, perché il nastro si chiuda.
            let turns = (std::f32::consts::TAU * radius * r.density)
                .round()
                .max(1.0);
            let ([red, green, blue, alpha], tint) = (r.colour, self.tint);
            for i in 0..SIDES {
                let (a, b) = (point(i), point(i + 1));
                let u = (i as f32 / SIDES as f32 * turns + self.age * r.speed).rem_euclid(1.0);
                out.push(Sprite {
                    texture: r.texture.clone(),
                    centre: (a + b) / 2.0,
                    half: [a.distance(b) / 2.0, r.height / 2.0],
                    angle: 0.0,
                    facing: Facing::Wall(b - a),
                    uv: [u, r.band[0], turns / SIDES as f32, r.band[1]],
                    colour: [
                        red * tint[0],
                        green * tint[1],
                        blue * tint[2],
                        alpha * tint[3],
                    ],
                    blend: Blend::Over,
                });
            }
        }
    }

    fn place(&self, p: &Particle) -> Vec3 {
        if p.look.linked {
            self.position + p.position
        } else {
            p.position
        }
    }

    fn advance(&mut self, dt: f32, dice: &mut Dice) {
        self.age += dt;
        for p in &mut self.particles {
            p.age += dt;
            p.angle += p.spin * dt;
            let strength = p.look.get("motionstrength");
            match p.look.motion {
                // Volo incerto: farfalle, scintille.
                3 => {
                    let push = Vec3::from([dice.swing(), dice.swing(), dice.swing()]);
                    p.velocity += push * strength * self.scale * dt * 4.0;
                }
                // Vortice attorno all'effetto.
                5 => {
                    let centre = if p.look.linked {
                        Vec3::ZERO
                    } else {
                        self.position
                    };
                    let (sin, cos) = (strength * dt).sin_cos();
                    let d = p.position - centre;
                    p.position =
                        centre + Vec3::new(d.x * cos - d.z * sin, d.y, d.x * sin + d.z * cos);
                }
                _ => {}
            }
            p.velocity.y += p.look.get("lift") * self.scale * dt;
            p.velocity *= p
                .look
                .get("multiplydamping")
                .clamp(0.0, 1.0)
                .powf(dt * 30.0);
            p.position += p.velocity * dt;
        }
        self.particles.retain(|p| p.age < p.look.get("desiredlife"));
        if self.stopped {
            return;
        }
        let recipe = self.recipe.clone();
        for (i, part) in recipe.parts.iter().enumerate().filter(|(_, p)| !p.quad) {
            let Some(look) = part.keys.at(self.age, self.strength) else {
                continue;
            };
            let rate = look.get("atomtoarearatio");
            let first = self.owed[i].is_none();
            let mut owed = self.owed[i].unwrap_or(0.0) + rate * dt;
            if first && rate <= 0.0 && !look.by_speed {
                owed = 1.0;
            }
            let births = owed.floor();
            self.owed[i] = Some(owed - births);
            if births < 1.0 {
                continue;
            }
            let look = Rc::new(look);
            for source in self.sources(part) {
                for _ in 0..births as u32 * look.spawn_amount.max(1) {
                    if self.particles.len() < MAX_PARTICLES {
                        let p = self.birth(i, &look, source, dice);
                        self.particles.push(p);
                    }
                }
            }
        }
    }

    fn birth(&self, part: usize, look: &Rc<Look>, source: Vec3, dice: &mut Dice) -> Particle {
        let n = |name| look.get(name);
        let start = Vec3::new(n("startposx"), n("startposy"), n("startposz"));
        let mut position =
            source + start * Vec3::from([dice.swing(), dice.swing(), dice.swing()]) * self.scale;
        if !look.linked {
            position += self.position;
        }
        let (low, high) = (
            n("mininitialverticalvelocity"),
            n("maxinitialverticalvelocity"),
        );
        let (sin, cos) = (dice.swing() * std::f32::consts::PI).sin_cos();
        let side = n("initialhorizontalvelocity") * dice.swing().abs().sqrt();
        let up = low + (high - low) * (dice.swing() * 0.5 + 0.5);
        Particle {
            part,
            position,
            velocity: Vec3::new(cos * side, up, sin * side) * self.scale,
            age: 0.0,
            angle: n("rotationstartvariation") * dice.swing(),
            spin: n("rotationvelvariation") * dice.swing(),
            size: 1.0 + n("sizevariation").min(1.0) * dice.swing(),
            seed: dice.roll(),
            look: look.clone(),
        }
    }

    fn sprites(&self, out: &mut Vec<Sprite>) {
        let tint = |look: &Look, rgb: [f32; 3], alpha: f32| {
            let [r, g, b, a] = self.tint;
            let c = rgb.map(linear);
            let alpha = (alpha / 255.0).clamp(0.0, 1.0) * a;
            (look.blend, [c[0] * r, c[1] * g, c[2] * b, alpha])
        };
        for p in &self.particles {
            let look = &*p.look;
            let n = |name| look.get(name);
            let t = p.age / n("desiredlife").max(1e-3);
            let mix = |a, b| n(a) + (n(b) - n(a)) * t;
            let mut alpha = mix("alpha", "alphaend");
            if look.fades {
                let (rise, fall) = (n("fadeinfraction"), n("fadeoutfraction"));
                alpha *= (t / rise.max(1e-3)).min(1.0);
                alpha *= ((1.0 - t) / (1.0 - fall).max(1e-3)).clamp(0.0, 1.0);
            }
            let rgb = [
                mix("red", "redend"),
                mix("green", "greenend"),
                mix("blue", "blueend"),
            ];
            let (Some(blend), colour) = tint(look, rgb, alpha) else {
                continue;
            };
            let size = mix("sizestart", "sizeend") * p.size * self.scale * HALF_SIDE;
            out.push(Sprite {
                texture: look.texture.clone(),
                centre: self.place(p),
                half: [
                    size * mix("widthfactorstart", "widthfactorend"),
                    size * mix("heightfactorstart", "heightfactorend"),
                ],
                angle: p.angle,
                facing: match look.rotation_type {
                    3 | 4 => Facing::Flat,
                    2 => Facing::Upright,
                    1 | 5 | 6 if p.velocity.length() > 0.01 => Facing::Along(p.velocity),
                    _ => Facing::Screen,
                },
                uv: look.uv(p.age, p.seed),
                colour,
                blend,
            });
        }
        if self.stopped {
            return;
        }
        for part in self.recipe.parts.iter().filter(|p| p.quad) {
            let Some(look) = part.keys.at(self.age, self.strength) else {
                continue;
            };
            let n = |name| look.get(name);
            let rgb = [n("red"), n("green"), n("blue")];
            let (Some(blend), colour) = tint(&look, rgb, n("alpha")) else {
                continue;
            };
            let side =
                |size, growth| ((n(size) + n(growth) * self.age) * self.scale / 2.0).max(0.0);
            for source in self.sources(part) {
                out.push(Sprite {
                    texture: look.texture.clone(),
                    centre: self.position + source,
                    half: [side("width", "dwidth"), side("height", "dheight")],
                    angle: n("rotation") + n("drotation") * self.age,
                    facing: match look.projection {
                        1 | 4 => Facing::Flat,
                        3 => Facing::Upright,
                        _ => Facing::Screen,
                    },
                    uv: look.uv(self.age, 0),
                    colour,
                    blend,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(pairs: &[(&str, &str)]) -> Values {
        let pairs = pairs.iter();
        Values(pairs.map(|(k, v)| (k.to_string(), v.to_string())).collect())
    }

    #[test]
    fn pages_live_inside_the_border() {
        // Quattro fiamme da un ottavo in un quarto della texture.
        let mut look = Look::new(&values(&[
            ("borderulower", "0.75"),
            ("borderuupper", "1"),
            ("bordervlower", "0.25"),
            ("bordervupper", "0.5"),
            ("uupper", "0.5"),
            ("vupper", "0.5"),
            ("animationtype", "1"),
            ("frametime", "0.1"),
        ]));
        assert_eq!(look.uv(0.0, 9), [0.75, 0.25, 0.125, 0.125]);
        assert_eq!(look.uv(0.15, 9), [0.875, 0.25, 0.125, 0.125]);
        assert_eq!(look.uv(0.25, 9), [0.75, 0.375, 0.125, 0.125]);
        assert_eq!(look.uv(0.45, 9), look.uv(0.05, 9));
        look.animation = 0;
        assert_eq!(look.uv(0.15, 9), look.uv(0.0, 9));
    }

    fn effects() -> Effects {
        let particle = |texture| {
            values(&[
                ("drawabletype", "14"),
                ("atomtoarearatio", "10"),
                ("desiredlife", "1"),
                ("maxinitialverticalvelocity", "2"),
                ("mininitialverticalvelocity", "2"),
                ("texturefilename", texture),
            ])
        };
        let set = values(&[
            ("numberofdrawables", "3"),
            ("drawable number 0 filename", "a.vep"),
            ("drawable number 1 filename", "k.vek"),
            ("drawable number 2 filename", "b.vep"),
            ("drawable number 2 spawns from -", "0"),
        ]);
        let quad = |width| values(&[("width", width), ("texturefilename", "q")]);
        let keys = values(&[
            ("drawabletype", "15"),
            ("ktype", "2"),
            ("totallife", "2"),
            ("firstfraction", "0"),
            ("firstfilename", "q1.veb"),
            ("secondfraction", "0.5"),
            ("secondfilename", "q2.veb"),
            ("thirdfraction", "0.75"),
            ("thirdfilename", "Nothing here fool."),
        ]);
        let list = [
            ("s.ves", set),
            ("a.vep", particle("a")),
            ("b.vep", particle("b")),
            ("k.vek", keys),
            ("q1.veb", quad("0")),
            ("q2.veb", quad("8")),
        ];
        Effects(list.into_iter().map(|(n, v)| (n.into(), v)).collect())
    }

    #[test]
    fn an_effect_is_born_spreads_and_fades_out() {
        let mut theatre = Theatre::new(effects(), None);
        let mut things = BTreeMap::new();
        things.insert(7, Thing::effect("s.ves", [0.0, 10.0, 0.0], 0.5));
        let mut step = |things: &_, seconds: f32| {
            for _ in 0..(seconds * 100.0) as u32 {
                theatre.advance(0.01, things);
            }
            let sprites = theatre.sprites();
            let count = |t: &str| sprites.iter().filter(|s| &*s.texture == t).count();
            let quad = sprites
                .iter()
                .find(|s| &*s.texture == "q")
                .map(|s| s.half[0]);
            (count("a"), count("b"), quad)
        };
        let (a, b, quad) = step(&things, 0.5);
        assert!((4..=6).contains(&a) && b > 0, "{a} {b}");
        // A metà fra 0 e 8, metà lato, in scala un mezzo.
        assert!((quad.unwrap() - 1.0).abs() < 0.1);
        assert_eq!(step(&things, 1.1).2, None);
        assert!((9..=11).contains(&step(&things, 1.0).0));
        things.clear();
        assert!(step(&things, 0.5).0 > 0);
        assert_eq!(step(&things, 1.0), (0, 0, None));
    }
}
