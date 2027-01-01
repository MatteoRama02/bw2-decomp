//! I due consiglieri che entrano in scena per parlare: 1 è il buono, 2 il cattivo.

use crate::Vec3;

/// Una scena recitata: animazione e battute che la accompagnano.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Act {
    pub clip: String,
    pub lines: Vec<usize>,
    /// Durata dell'animazione; è più lunga delle voci, che hanno quindi delle pause.
    pub seconds: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Aim {
    Place(Vec3),
    Thing(u32),
}

#[derive(Debug, Clone, Default)]
pub struct Advisor {
    pub on_stage: bool,
    /// Punto dello schermo in cui lo vuole lo script, da 0 a 1 con y verso il basso.
    pub spot: Option<[f32; 2]>,
    /// Ciò che sta indicando.
    pub aim: Option<Aim>,
    /// Scena recitata, istante in cui è cominciata e punto dello schermo, da 0 a 1.
    pub act: Option<(usize, f32, [f32; 2])>,
}

#[derive(Debug, Clone, Default)]
pub struct Advisors {
    pub both: [Advisor; 2],
    /// Scene disponibili, nell'ordine in cui gli script le indicano.
    pub acts: Vec<Act>,
    /// Chi dice ogni battuta: 1, 2, oppure 0 per tutti gli altri.
    pub speakers: Vec<u8>,
    /// Battute dell'ultima scena e quando sono cominciate.
    said: (f32, Vec<usize>),
}

impl Advisors {
    pub(crate) fn get(&mut self, number: u32) -> Option<&mut Advisor> {
        self.both.get_mut((number as usize).checked_sub(1)?)
    }

    pub(crate) fn enter(&mut self, number: u32) {
        if let Some(a) = self.get(number) {
            a.on_stage = true;
        }
    }

    pub(crate) fn leave(&mut self, number: u32) {
        if let Some(a) = self.get(number) {
            *a = Advisor::default();
        }
    }

    pub(crate) fn point(&mut self, number: u32, aim: Aim) {
        if let Some(a) = self.get(number) {
            (a.on_stage, a.aim) = (true, Some(aim));
        }
    }

    pub(crate) fn fly(&mut self, number: u32, spot: [f32; 2]) {
        if let Some(a) = self.get(number) {
            a.spot = Some(spot);
        }
    }

    pub(crate) fn stop_pointing(&mut self, number: u32) {
        if let Some(a) = self.get(number) {
            a.aim = None;
        }
    }

    /// Fa recitare una scena; restituisce le battute da dire. Quando i due recitano insieme
    /// hanno le stesse battute: si dicono una volta sola.
    pub(crate) fn play(&mut self, number: u32, act: usize, at: [f32; 2], now: f32) -> Vec<usize> {
        let lines = self.acts.get(act).map_or(Vec::new(), |a| a.lines.clone());
        if let Some(a) = self.get(number) {
            (a.on_stage, a.act) = (true, Some((act, now, at)));
        }
        if lines.is_empty() || (now - self.said.0 < 0.5 && self.said.1 == lines) {
            return Vec::new();
        }
        self.said = (now, lines.clone());
        lines
    }

    pub(crate) fn speaks(&self, number: u32, line: usize) -> bool {
        number > 0
            && self
                .speakers
                .get(line)
                .is_some_and(|&s| u32::from(s) == number)
    }
}
