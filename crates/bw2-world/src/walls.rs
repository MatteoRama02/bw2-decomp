//! Mura e porte: chi è a piedi in un plotone non le attraversa.
//!
//! I tracciati vengono dai file dell'isola. Che i soldati sfondino le porte chiuse, quanto
//! resistono e quanto costa girarci attorno sono scelte fatte a occhio.

use crate::{fixture::Placed, thing, town::flat, Thing, Vec3, World};
use bw2_script::vm::Value;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

type Point = [f32; 2];

/// Lato di una casella della mappa dei percorsi, e quante ce ne sono per lato.
const CELL: f32 = 4.0;
const SIDE: usize = 640;
/// Quanto lontano dai muri si cammina.
const CLEAR: f32 = 4.5;
/// Costi di una casella: terreno piano, ripido, acqua, muro, porta da sfondare.
const FLAT: u32 = 10;
const STEEP: u32 = 200;
const WET: u32 = 300;
const WALL: u32 = 100_000;
const SHUT: u32 = 150;
/// Pendenza oltre la quale si preferisce girare al largo.
const SLOPE: f32 = 0.9;
/// Quanto prima di una porta ci si ferma.
const FRONT: f32 = 9.0;
/// Secondi di colpi di un solo uomo per abbattere una porta.
const STRENGTH: f32 = 600.0;
/// Massi che reggono un pezzo di muro e una porta.
const BLOWS: u32 = 3;
const GATE_BLOWS: f32 = 4.0;
/// Metà del varco lasciato da un pezzo abbattuto.
const GAP: f32 = 3.0;
/// Le porte si aprono da sole ai propri soldati a questa distanza.
const WELCOME: f32 = 14.0;

/// Una porta: due torrioni e le ante fra loro.
#[derive(Debug, Clone)]
pub struct Gate {
    pub ends: [Point; 2],
    pub town: Option<u32>,
    pub leaves: Vec<Placed>,
    open: bool,
    /// Quanto resiste ancora.
    strength: f32,
    /// Ante spalancate, e gli oggetti che le disegnano da quando si sono mosse.
    wide: bool,
    drawn: Vec<u32>,
}

impl Gate {
    pub fn new(ends: [Point; 2], town: Option<u32>, leaves: Vec<Placed>) -> Self {
        Self {
            ends,
            town,
            leaves,
            open: false,
            strength: STRENGTH,
            wide: false,
            drawn: Vec::new(),
        }
    }

    fn middle(&self) -> Point {
        let [a, b] = self.ends;
        [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
    }

    /// Direzione in cui la si attraversa.
    fn across(&self) -> Point {
        let [a, b] = self.ends;
        let (x, z) = (b[0] - a[0], b[1] - a[1]);
        let long = x.hypot(z).max(0.01);
        [-z / long, x / long]
    }

    fn is_open(&self) -> bool {
        self.open || self.strength <= 0.0
    }
}

/// Un tratto di strada di un plotone.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Leg {
    To(Vec3),
    /// Porta da sfondare, se è ancora chiusa.
    Break(usize),
}

/// Un pezzo di muro, che le catapulte possono abbattere.
#[derive(Debug, Clone)]
pub struct Block {
    part: Placed,
    /// Colpi che regge ancora.
    left: u32,
    /// Oggetto con cui lo conoscono gli script.
    id: Option<u32>,
}

impl Block {
    pub fn new(part: Placed) -> Self {
        let left = BLOWS;
        Self {
            part,
            left,
            id: None,
        }
    }

    fn at(&self) -> Vec3 {
        let [x, y, z, ..] = self.part.1;
        [x, y, z]
    }
}

#[derive(Default)]
pub struct Walls {
    pub blocks: Vec<Block>,
    pub lines: Vec<Vec<Point>>,
    pub gates: Vec<Gate>,
    grid: Option<Grid>,
}

struct Grid {
    cost: Vec<u32>,
    /// Caselle sotto una porta.
    gates: HashMap<usize, usize>,
}

fn cell(p: Point) -> usize {
    let at = |v: f32| ((v / CELL).max(0.0) as usize).min(SIDE - 1);
    at(p[1]) * SIDE + at(p[0])
}

fn centre(i: usize) -> Point {
    [i % SIDE, i / SIDE].map(|v| (v as f32 + 0.5) * CELL)
}

/// Punti a distanza regolare fra due estremi.
fn samples(a: Point, b: Point, step: f32) -> impl Iterator<Item = Point> {
    let count = ((a[0] - b[0]).hypot(a[1] - b[1]) / step).ceil().max(1.0) as usize;
    (0..=count).map(move |i| {
        let t = i as f32 / count as f32;
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    })
}

fn cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let turn = |p: Point, q: Point, r: Point| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    turn(a, b, c) * turn(a, b, d) < 0.0 && turn(c, d, a) * turn(c, d, b) < 0.0
}

impl Grid {
    fn new(walls: &Walls, water: f32, ground: Option<&dyn Fn(f32, f32) -> f32>) -> Self {
        let mut cost = vec![FLAT; SIDE * SIDE];
        if let Some(ground) = ground {
            let height: Vec<f32> = (0..SIDE * SIDE)
                .map(|i| ground(centre(i)[0], centre(i)[1]))
                .collect();
            for (i, c) in cost.iter_mut().enumerate() {
                let rise = |j: usize| (height.get(j).unwrap_or(&height[i]) - height[i]).abs();
                if height[i] < water {
                    *c = WET;
                } else if rise(i + 1).max(rise(i + SIDE)) > SLOPE * CELL {
                    *c = STEEP;
                }
            }
        }
        let shut = walls.gates.iter().map(|g| g.ends.to_vec());
        for line in walls.lines.iter().cloned().chain(shut) {
            for w in line.windows(2) {
                for p in samples(w[0], w[1], CELL / 2.0) {
                    let reach = (CLEAR / CELL).ceil() as i32;
                    for (dx, dz) in
                        (-reach..=reach).flat_map(|x| (-reach..=reach).map(move |z| (x, z)))
                    {
                        let i = cell([p[0] + dx as f32 * CELL, p[1] + dz as f32 * CELL]);
                        let c = centre(i);
                        if (c[0] - p[0]).hypot(c[1] - p[1]) < CLEAR {
                            cost[i] = WALL;
                        }
                    }
                }
            }
        }
        // Sotto le porte resta un passaggio.
        let mut gates = HashMap::new();
        for (n, g) in walls.gates.iter().enumerate() {
            let (m, d) = (g.middle(), g.across());
            let end = |s: f32| [m[0] + d[0] * s, m[1] + d[1] * s];
            for p in samples(end(-FRONT), end(FRONT), 1.0) {
                cost[cell(p)] = FLAT;
                if (p[0] - m[0]).hypot(p[1] - m[1]) < CELL {
                    gates.insert(cell(p), n);
                }
            }
        }
        Self { cost, gates }
    }

    /// La strada meno faticosa, casella per casella.
    fn search(&self, from: Point, to: Point, pass: &[bool]) -> Vec<usize> {
        let (start, goal) = (cell(from), cell(to));
        let price = |i: usize| match self.gates.get(&i) {
            Some(&g) if !pass[g] => SHUT,
            _ => self.cost[i],
        };
        let guess = |i: usize| {
            let d = |a: usize, b: usize| a.abs_diff(b) as u32;
            let (x, z) = (d(i % SIDE, goal % SIDE), d(i / SIDE, goal / SIDE));
            (x.max(z) * 10 + x.min(z) * 4) * FLAT / 10
        };
        let mut best = vec![u32::MAX; SIDE * SIDE];
        let mut before = vec![usize::MAX; SIDE * SIDE];
        let mut open = BinaryHeap::from([Reverse((guess(start), start))]);
        best[start] = 0;
        while let Some(Reverse((sum, i))) = open.pop() {
            if i == goal {
                break;
            }
            if sum > best[i] + guess(i) {
                continue;
            }
            let (x, z) = ((i % SIDE) as i32, (i / SIDE) as i32);
            for (dx, dz) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
                let (u, v) = (x + dx, z + dz);
                let inside = |c: i32| (0..SIDE as i32).contains(&c);
                if (dx, dz) == (0, 0) || !inside(u) || !inside(v) {
                    continue;
                }
                let j = v as usize * SIDE + u as usize;
                let long = if dx != 0 && dz != 0 { 14 } else { 10 };
                let next = best[i] + price(j) * long / 10;
                if next < best[j] {
                    (best[j], before[j]) = (next, i);
                    open.push(Reverse((next + guess(j), j)));
                }
            }
        }
        let mut path = vec![goal];
        while let Some(&i) = path.last().filter(|&&i| before[i] != usize::MAX) {
            path.push(before[i]);
        }
        path.reverse();
        path
    }

    /// Toglie le tappe inutili fra due punti.
    fn straighten(&self, points: &[Point]) -> Vec<Point> {
        let clear =
            |a: Point, b: Point| samples(a, b, CELL / 2.0).all(|p| self.cost[cell(p)] == FLAT);
        let mut out = Vec::new();
        let mut i = 0;
        while i + 1 < points.len() {
            let far = (i + 1..points.len()).rev();
            let mut far = far.filter(|&j| clear(points[i], points[j]));
            i = far.next().unwrap_or(i + 1);
            out.push(points[i]);
        }
        out
    }
}

/// Un tracciato senza la parte vicina a un punto.
fn cut(line: &[Point], [x, z]: Point) -> Vec<Vec<Point>> {
    let gone = |p: &Point| (p[0] - x).hypot(p[1] - z) < GAP;
    let near = |w: &[Point]| samples(w[0], w[1], 0.5).any(|p| gone(&p));
    if !line.windows(2).any(near) {
        return vec![line.to_vec()];
    }
    let mut all = vec![Vec::new()];
    for w in line.windows(2) {
        // I tratti lontani restano com'erano, con i loro estremi soltanto.
        let step = if near(w) { 0.5 } else { f32::MAX };
        for p in samples(w[0], w[1], step) {
            if gone(&p) {
                all.push(Vec::new());
            } else if let Some(last) = all.last_mut() {
                last.push(p);
            }
        }
    }
    all.retain(|l| l.len() > 1);
    all
}

impl World {
    /// Il pezzo di mura più vicino a un punto, come oggetto per gli script.
    pub(crate) fn wall_at(&mut self, at: Vec3, reach: f32) -> Option<u32> {
        let all = self.walls.blocks.iter().enumerate();
        let near = all.map(|(i, b)| (flat(b.at(), at), i));
        let near = near.filter(|(far, _)| *far <= reach);
        let (_, i) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let block = &self.walls.blocks[i];
        if block.id.is_some() {
            return block.id;
        }
        let mut t = Thing::new(thing::WALL, 0, block.at());
        t.fixed = true;
        let id = self.new_id().bits;
        self.things.insert(id, t);
        self.walls.blocks[i].id = Some(id);
        Some(id)
    }

    /// Un masso colpisce le mura e le porte vicine che non sono di chi l'ha tirato.
    pub(crate) fn breach(&mut self, at: Vec3, reach: f32, side: u32) {
        let mut gates = std::mem::take(&mut self.walls.gates);
        for g in &mut gates {
            let [x, z] = g.middle();
            if flat([x, 0.0, z], at) < reach && !self.lets_in(g, side) {
                g.strength -= STRENGTH / GATE_BLOWS;
            }
        }
        self.walls.gates = gates;
        let all = self.walls.blocks.iter().enumerate();
        let near = all.map(|(i, b)| (flat(b.at(), at), i));
        let near = near.filter(|(far, _)| *far < reach);
        let Some((_, i)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            return;
        };
        self.walls.blocks[i].left -= 1;
        if self.walls.blocks[i].left > 0 {
            return;
        }
        let block = self.walls.blocks.swap_remove(i);
        let [x, _, z] = block.at();
        block.id.into_iter().for_each(|id| self.remove(id));
        self.taken.push(block.part);
        let lines = self.walls.lines.iter();
        self.walls.lines = lines.flat_map(|l| cut(l, [x, z])).collect();
        self.walls.grid = None;
        // Chi è in marcia ripensa la strada.
        for p in &mut self.army.platoons {
            if !p.legs.is_empty() {
                (p.marching, p.legs) = (None, Default::default());
            }
        }
    }

    /// Dov'è una porta, se per quella parte è ancora chiusa.
    pub(crate) fn shut(&self, gate: usize, side: u32) -> Option<Vec3> {
        let g = self.walls.gates.get(gate)?;
        let [x, z] = g.middle();
        (!self.lets_in(g, side)).then(|| self.on_ground([x, 0.0, z]))
    }

    /// Vero se da un punto all'altro c'è una strada senza muri né porte chiuse.
    pub(crate) fn reachable(&mut self, from: Vec3, to: Vec3, side: u32) -> bool {
        let legs = self.way(from, to, side);
        let mut here = from;
        for leg in &legs {
            match leg {
                Leg::To(p) if self.walled(here, *p, side) => return false,
                Leg::To(p) => here = *p,
                Leg::Break(g) if self.shut(*g, side).is_some() => return false,
                Leg::Break(_) => {}
            }
        }
        !self.walled(here, to, side)
    }

    /// Vero se quella parte può attraversare una porta.
    fn lets_in(&self, gate: &Gate, side: u32) -> bool {
        gate.is_open() || self.side(gate.town) == side
    }

    /// Vero se fra due punti c'è un muro, o una porta chiusa per quella parte.
    pub(crate) fn walled(&self, a: Vec3, b: Vec3, side: u32) -> bool {
        let (a, b) = ([a[0], a[2]], [b[0], b[2]]);
        let mut lines = self.walls.lines.iter().flat_map(|l| l.windows(2));
        lines.any(|w| cross(a, b, w[0], w[1]))
            || self
                .walls
                .gates
                .iter()
                .any(|g| cross(a, b, g.ends[0], g.ends[1]) && !self.lets_in(g, side))
    }

    /// Le tappe per arrivare in un posto girando attorno alle mura; vuote se si va dritti.
    pub(crate) fn way(&mut self, from: Vec3, to: Vec3, side: u32) -> Vec<Leg> {
        if !self.walled(from, to, side) {
            return Vec::new();
        }
        if self.walls.grid.is_none() {
            let grid = Grid::new(&self.walls, self.water, self.ground.as_deref());
            self.walls.grid = Some(grid);
        }
        let Some(grid) = &self.walls.grid else {
            return Vec::new();
        };
        let pass: Vec<bool> = self
            .walls
            .gates
            .iter()
            .map(|g| self.lets_in(g, side))
            .collect();
        let (a, b) = ([from[0], from[2]], [to[0], to[2]]);
        let mut legs = Vec::new();
        let mut stretch = vec![a];
        let mut last = None;
        let far = |stretch: &mut Vec<Point>, legs: &mut Vec<Leg>| {
            let points = grid.straighten(stretch);
            legs.extend(points.into_iter().map(|p| Leg::To([p[0], 0.0, p[1]])));
            stretch.clear();
        };
        for i in grid.search(a, b, &pass) {
            let gate = grid.gates.get(&i).copied();
            let Some(n) = gate else {
                stretch.push(centre(i));
                continue;
            };
            if last == Some(n) {
                continue;
            }
            last = Some(n);
            let g = &self.walls.gates[n];
            let (m, d) = (g.middle(), g.across());
            let here = stretch.last().copied().unwrap_or(a);
            let behind = (here[0] - m[0]) * d[0] + (here[1] - m[1]) * d[1] < 0.0;
            let sign = if behind { 1.0 } else { -1.0 };
            let at = |s: f32| [m[0] + d[0] * s * sign, m[1] + d[1] * s * sign];
            // Le ultime caselle prima della porta le sostituisce il punto davanti alle ante.
            while stretch.len() > 1
                && stretch
                    .last()
                    .is_some_and(|p| (p[0] - m[0]).hypot(p[1] - m[1]) < FRONT)
            {
                stretch.pop();
            }
            stretch.push(at(-FRONT));
            far(&mut stretch, &mut legs);
            legs.push(Leg::Break(n));
            stretch.push(at(FRONT));
            legs.push(Leg::To([at(FRONT)[0], 0.0, at(FRONT)[1]]));
        }
        if stretch.len() > 1 {
            // L'arrivo vero lo decide l'ordine.
            stretch.pop();
            far(&mut stretch, &mut legs);
        }
        for leg in &mut legs {
            if let Leg::To(p) = leg {
                *p = self.on_ground(*p);
            }
        }
        legs
    }

    /// Un gruppo colpisce una porta chiusa; vero quando si può passare.
    pub(crate) fn batter(&mut self, gate: usize, men: &[u32], side: u32, dt: f32) -> bool {
        let Some(g) = self.walls.gates.get(gate) else {
            return true;
        };
        if self.lets_in(g, side) {
            return true;
        }
        let [x, z] = g.middle();
        for (i, id) in men.iter().enumerate() {
            if let Some(t) = self.things.get_mut(id).filter(|t| !t.busy() && !t.carried) {
                t.face([x, 0.0, z]);
                t.act = Some(crate::Act {
                    clip: format!("a_p_meleecombat_swing0{}", i % 2 + 1),
                    time: 0.0,
                    loops: 1.0,
                });
            }
        }
        self.walls.gates[gate].strength -= men.len() as f32 * dt * self.speed;
        false
    }

    /// La porta più vicina a un punto.
    fn gate_at(&self, at: Vec3, reach: f32) -> Option<usize> {
        let far = |g: &Gate| (g.middle()[0] - at[0]).hypot(g.middle()[1] - at[2]);
        let all = self.walls.gates.iter().enumerate();
        all.map(|(i, g)| (far(g), i))
            .filter(|(d, _)| *d < reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i)| i)
    }

    pub(crate) fn gate_open(&self, id: u32) -> bool {
        let gate = self.gate_at(self.position(id), 15.0);
        gate.is_some_and(|g| self.walls.gates[g].is_open())
    }

    pub(crate) fn set_gate(&mut self, id: u32, open: bool) {
        if let Some(g) = self.gate_at(self.position(id), 15.0) {
            self.walls.gates[g].open = open;
        }
    }

    /// Un clic su una propria porta la apre o la chiude.
    pub(crate) fn press_gate(&mut self) -> bool {
        let near = self.gate_at(self.hand.position, 9.0);
        let Some(g) = near.filter(|&g| self.ours(self.walls.gates[g].town)) else {
            return false;
        };
        self.walls.gates[g].open ^= true;
        true
    }

    /// Le ante seguono lo stato delle porte, e si aprono da sole ai propri soldati.
    pub(crate) fn swing(&mut self) {
        if self.walls.gates.is_empty() {
            return;
        }
        let mut gates = std::mem::take(&mut self.walls.gates);
        for g in &mut gates {
            let [x, z] = g.middle();
            let side = self.side(g.town);
            let mut all = self.army.platoons.iter();
            let friend = all.any(|p| {
                self.flock_side(p) == side
                    && p.men
                        .iter()
                        .any(|&id| flat(self.position(id), [x, 0.0, z]) < WELCOME)
            });
            let wide = g.is_open() || friend;
            if wide == g.wide {
                continue;
            }
            g.wide = wide;
            if g.drawn.is_empty() {
                self.taken.extend(g.leaves.iter().cloned());
                for (model, at) in &g.leaves {
                    let id = self.new_id().bits;
                    let mut leaf = Thing::new(thing::LEAF, 0, [at[0], at[1], at[2]]);
                    leaf.mesh = Some(model.clone());
                    leaf.fixed = true;
                    leaf.set_property(thing::SCALE, Value::float(at[3]), None);
                    self.things.insert(id, leaf);
                    g.drawn.push(id);
                }
            }
            for (i, (id, (_, [.., cos, sin]))) in g.drawn.iter().zip(&g.leaves).enumerate() {
                // Le due ante girano in versi opposti e finiscono dalla stessa parte.
                let turn = if i % 2 == 0 { 1.0 } else { -1.0 };
                let (cos, sin) = if wide {
                    (-sin * turn, cos * turn)
                } else {
                    (*cos, *sin)
                };
                if let Some(t) = self.things.get_mut(id) {
                    t.facing = [sin, -cos];
                }
            }
        }
        self.walls.gates = gates;
    }
}
