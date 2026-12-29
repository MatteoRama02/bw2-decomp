//! Ora del giorno e cieli particolari dei miracoli.
//!
//! Quanto si sposta il sole trascinandolo è scelto a occhio.

use crate::{camera::Glide, World};

/// Ore di luce: gli script fanno cominciare la notte alle 21 e finire alle 3.
const LIGHT: [f32; 2] = [3.0, 21.0];
/// Ore per ogni radiante percorso dalla mano nel cielo.
const DRAG: f32 = 12.0;
/// Secondi che il sole impiega ad arrivare all'ora scelta.
const TURN: f32 = 2.0;
/// Sotto questa differenza, in ore, l'ora non è cambiata davvero.
const LEAST: f32 = 0.1;

/// Chi gioca tiene il cielo.
struct Grasp {
    /// Dove puntava la mano all'inizio, in radianti attorno all'orizzonte.
    from: f32,
    /// Ore da aggiungere o togliere.
    by: f32,
}

pub struct Sky {
    /// Può uscire da 0–24 mentre il sole gira.
    hour: Glide<1>,
    /// Minuti veri che durano il giorno e la notte.
    pub day: [f32; 2],
    /// Il tempo passa da solo.
    running: bool,
    /// La mano punta il cielo, e in che direzione.
    aim: Option<f32>,
    grasp: Option<Grasp>,
    /// Quante volte chi gioca ha cambiato l'ora.
    pub(crate) changes: u32,
    /// Cielo di un miracolo e quanto è comparso.
    special: Option<(String, Glide<1>)>,
}

impl Default for Sky {
    fn default() -> Self {
        Self {
            hour: Glide::still([12.0]),
            day: [40.0, 10.0],
            running: true,
            aim: None,
            grasp: None,
            changes: 0,
            special: None,
        }
    }
}

impl Sky {
    /// Ora del giorno, da 0 a 24.
    pub fn hour(&self) -> f32 {
        self.hour.value()[0].rem_euclid(24.0)
    }

    /// Ora scelta da chi sta tenendo il cielo.
    pub fn chosen(&self) -> Option<f32> {
        let by = self.grasp.as_ref()?.by;
        Some((self.hour() + by).rem_euclid(24.0))
    }

    /// Nome del cielo di un miracolo, e quanto copre quello normale.
    pub fn special(&self) -> Option<(&str, f32)> {
        let (name, much) = self.special.as_ref()?;
        Some((name, much.value()[0]))
    }

    /// Dove punta la mano, se punta il cielo.
    pub fn aim(&mut self, at: Option<f32>) {
        self.aim = at;
        if let (Some(g), Some(at)) = (&mut self.grasp, at) {
            use std::f32::consts::{PI, TAU};
            let turn = (at - g.from + PI).rem_euclid(TAU) - PI;
            g.by = (turn * DRAG).clamp(-12.0, 12.0);
        }
    }

    /// La mano sta tenendo il cielo.
    pub fn held(&self) -> bool {
        self.grasp.is_some()
    }

    /// Prende il cielo, se la mano lo indica.
    pub fn hold(&mut self) -> bool {
        self.grasp = self.aim.map(|from| Grasp { from, by: 0.0 });
        self.held()
    }

    pub(crate) fn let_go(&mut self) {
        let Some(g) = self.grasp.take().filter(|g| g.by.abs() >= LEAST) else {
            return;
        };
        let now = self.hour();
        self.hour = Glide::still([now]);
        self.hour.go([now + g.by], TURN, (0.0, 0.0));
        self.changes += 1;
    }

    pub(crate) fn pointed(&self) -> bool {
        self.aim.is_some()
    }

    pub(crate) fn set(&mut self, hour: f32) {
        self.hour = Glide::still([hour]);
    }

    /// Il tempo va solo avanti: per tornare a poco prima si passa per tutto il giorno.
    pub(crate) fn go(&mut self, to: f32, seconds: f32) {
        let now = self.hour();
        self.hour = Glide::still([now]);
        let to = now + (to - now).rem_euclid(24.0);
        self.hour.go([to], seconds, (0.0, 0.0));
    }

    pub(crate) fn run(&mut self, on: bool) {
        self.running = on;
    }

    pub(crate) fn moving(&self) -> bool {
        !self.hour.done()
    }

    /// `DEFAULT` riporta il cielo normale.
    pub(crate) fn define(&mut self, name: &str, seconds: f32) {
        let much = self.special().map_or(0.0, |s| s.1);
        let to = if name == "default" { 0.0 } else { 1.0 };
        let mut glide = Glide::still([much]);
        glide.go([to], seconds, (0.0, 0.0));
        if to > 0.0 {
            self.special = Some((name.to_owned(), glide));
        } else if let Some((_, much)) = &mut self.special {
            *much = glide;
        }
    }

    pub(crate) fn advance(&mut self, dt: f32) {
        if self.moving() {
            self.hour.advance(dt);
        } else if self.running && !self.held() {
            let now = self.hour();
            let [from, to] = LIGHT;
            let (hours, minutes) = if (from..to).contains(&now) {
                (to - from, self.day[0])
            } else {
                (24.0 - to + from, self.day[1])
            };
            self.hour = Glide::still([now + dt * hours / (minutes * 60.0)]);
        }
        if let Some((_, much)) = &mut self.special {
            much.advance(dt);
            if much.done() && much.value()[0] <= 0.0 {
                self.special = None;
            }
        }
    }
}

impl World {
    /// Ora mostrata a chi sta scegliendo.
    pub fn sundial(&self) -> Option<String> {
        // Di dieci minuti in dieci, perché si legga mentre cambia.
        let minutes = (self.sky.chosen()? * 6.0) as u32 * 10;
        Some(format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_only_goes_forward_for_the_scripts() {
        let mut s = Sky::default();
        s.set(20.77);
        s.go(20.75, 1.0);
        s.advance(0.5);
        assert!(s.moving() && (s.hour() - 8.76).abs() < 0.01, "{}", s.hour());
        s.advance(0.6);
        assert!(!s.moving() && (s.hour() - 20.75).abs() < 0.01);
        s.run(false);
        s.advance(100.0);
        assert!((s.hour() - 20.75).abs() < 0.01);
        s.run(true);
        // Di giorno un'ora dura 133 secondi, di notte 100.
        s.set(12.0);
        s.advance(40.0 * 60.0 / 18.0);
        assert!((s.hour() - 13.0).abs() < 0.01);
        s.set(22.0);
        s.advance(100.0);
        assert!((s.hour() - 23.0).abs() < 0.01);
    }

    #[test]
    fn the_player_drags_the_sun() {
        let mut s = Sky::default();
        assert!(!s.hold());
        s.aim(Some(3.0));
        assert!(s.hold());
        // Un clic a mano ferma non conta.
        s.let_go();
        assert_eq!((s.changes, s.moving()), (0, false));
        s.hold();
        // Attraverso il punto in cui l'angolo ricomincia da capo.
        s.aim(Some(3.5 - std::f32::consts::TAU));
        assert!((s.chosen().unwrap() - 18.0).abs() < 0.01);
        assert!((s.hour() - 12.0).abs() < 0.01);
        s.let_go();
        assert!(s.changes == 1 && s.moving());
        s.advance(TURN);
        assert!(!s.moving() && (s.hour() - 18.0).abs() < 0.01);
    }

    #[test]
    fn a_miracle_changes_the_sky_and_gives_it_back() {
        let mut s = Sky::default();
        s.define("volcano", 10.0);
        s.advance(5.0);
        assert_eq!(s.special(), Some(("volcano", 0.5)));
        s.advance(5.0);
        s.define("default", 5.0);
        s.advance(2.5);
        assert_eq!(s.special(), Some(("volcano", 0.5)));
        s.advance(2.6);
        assert_eq!(s.special(), None);
    }
}
