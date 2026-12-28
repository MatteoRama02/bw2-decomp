//! Come chi gioca muove la telecamera, e le dimostrazioni che glielo insegnano.

use crate::{Vec3, World};

/// Comandi, con il numero che usano gli script.
pub const MOVE: u32 = 0;
pub const ACT: u32 = 1;
pub const TURN: u32 = 12;

/// Totali di partita che contano i movimenti: numeri usati da `GET_TOTAL_STATISTIC`.
const ZOOMED: [u32; 2] = [274, 275];
const TURNED: [u32; 2] = [277, 278];
const TILTED: [u32; 2] = [280, 281];
/// Quanto movimento vale uno scatto dei totali: scelto a occhio, così che un tremito non conti.
const CLICK: f32 = 0.09;

/// Un movimento della telecamera chiesto da chi gioca.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Motion {
    /// Radianti, positivi trascinando a sinistra.
    Turn(f32),
    /// Radianti, positivi alzandosi.
    Tilt(f32),
    /// Scatti della rotellina, positivi avvicinandosi.
    Zoom(f32),
}

/// Movimenti permessi in questo momento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Freedom {
    pub sideways: bool,
    pub forward: bool,
    pub turn: bool,
    pub tilt: bool,
    pub zoom: bool,
}

/// Fotogramma di una dimostrazione.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Take {
    pub time: f32,
    pub hand: Vec3,
    pub eye: Vec3,
    pub focus: Vec3,
}

#[derive(Debug, Clone, Default)]
pub struct Steering {
    /// Valore di `SET_INTERFACE_INTERACTION`: 0 lascia fare tutto.
    pub(crate) mode: u32,
    /// Movimento di ogni tipo e verso.
    zoomed: [f32; 2],
    turned: [f32; 2],
    tilted: [f32; 2],
    /// Dimostrazione in corso e a che punto è.
    pub(crate) demo: Option<(String, f32)>,
}

impl Steering {
    /// La mano libera di fare solo ciò che permette la lezione `mode`.
    pub fn lesson(mode: u32) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }

    /// Le lezioni di `Land1Tutorial` permettono un movimento alla volta. Il significato dei
    /// numeri viene da ciò che ciascuna insegna; 15 ferma tutto fra un tentativo e l'altro.
    pub fn freedom(&self) -> Freedom {
        let only = |mode| self.mode == mode;
        let all = !matches!(self.mode, 3 | 5 | 10 | 15 | 18 | 19);
        Freedom {
            sideways: all || only(19),
            forward: all || only(18),
            turn: all || only(3),
            tilt: all || only(10),
            zoom: all || only(5),
        }
    }

    pub(crate) fn total(&self, number: u32) -> Option<f32> {
        let of = |numbers: [u32; 2], amounts: [f32; 2], unit: f32| {
            let i = numbers.iter().position(|&n| n == number)?;
            Some((amounts[i] / unit).floor())
        };
        of(ZOOMED, self.zoomed, 1.0)
            .or_else(|| of(TURNED, self.turned, CLICK))
            .or_else(|| of(TILTED, self.tilted, CLICK))
    }
}

impl World {
    /// Tiene il conto di un movimento, che gli script delle lezioni controllano.
    pub fn steered(&mut self, motion: Motion) {
        let s = &mut self.steering;
        let (sums, amount, first) = match motion {
            Motion::Zoom(a) => (&mut s.zoomed, a, a < 0.0),
            Motion::Turn(a) => (&mut s.turned, a, a < 0.0),
            Motion::Tilt(a) => (&mut s.tilted, a, a > 0.0),
        };
        sums[usize::from(!first)] += amount.abs();
    }

    /// Punto toccato dalla mano nella dimostrazione in corso.
    pub fn demonstration(&self) -> Option<Vec3> {
        self.steering.demo.as_ref().map(|_| self.hand.position)
    }

    pub(crate) fn demonstrate(&mut self, dt: f32) {
        let Some((name, time)) = &mut self.steering.demo else {
            return;
        };
        *time += dt;
        let takes = self.demos.get(name).map_or(&[][..], Vec::as_slice);
        let next = takes.partition_point(|t| t.time <= *time);
        let (Some(b), Some(a)) = (takes.get(next), next.checked_sub(1).map(|i| takes[i])) else {
            self.steering.demo = None;
            self.hand.action = None;
            return;
        };
        let k = (*time - a.time) / (b.time - a.time);
        let between = |a: Vec3, b: Vec3| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k);
        // La registrazione non dice quale tasto è premuto: lo si capisce dalla telecamera.
        let gap = |a: Vec3, b: Vec3| (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max);
        let aim = |t: &Take| {
            let d: Vec3 = std::array::from_fn(|i| t.focus[i] - t.eye[i]);
            let long = d.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-3);
            d.map(|v| v / long)
        };
        self.hand.action = if gap(aim(&a), aim(b)) > 1e-3 {
            Some(TURN)
        } else {
            (gap(a.eye, b.eye) > 1e-2).then_some(MOVE)
        };
        let (hand, eye, focus) = (
            between(a.hand, b.hand),
            between(a.eye, b.eye),
            between(a.focus, b.focus),
        );
        self.hand.position = hand;
        self.look(eye, focus);
    }
}
