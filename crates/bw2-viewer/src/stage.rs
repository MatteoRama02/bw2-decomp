//! I due consiglieri, disegnati davanti alla telecamera.
//!
//! Gli script dicono solo chi entra, chi esce e che cosa indica: posto sullo schermo, misura e
//! gesti durante le battute sono scelti a occhio.

use crate::{actors::Figure, camera::Camera};
use bw2_world::{AdvisorAct, Aim, World};
use glam::{Mat3, Quat, Vec3};

const MODELS: [&str; 2] = ["badvisor_good", "badvisor_evil"];
const LETTERS: [char; 2] = ['g', 'e'];
/// Il buono sta a destra e il cattivo a sinistra, come nelle scene e quando gli script scelgono.
const SIDES: [f32; 2] = [1.0, -1.0];
/// Gli script contano su uno schermo 4:3.
const ASPECT: f32 = 4.0 / 3.0;
/// Distanza dalla telecamera: abbastanza vicino da non finire dietro al terreno.
const DEPTH: f32 = 2.0;
/// Altezza a riposo del modello, e quanta parte dello schermo occupa.
const HEIGHT: f32 = 98.0;
const SHARE: f32 = 0.3;
/// Punto del modello che sta nel posto assegnato: il busto, o il centro comune delle scene.
const BODY: [f32; 2] = [0.0, 25.0];
const SCENE: [f32; 2] = [40.0, 55.0];
/// Quanto dura l'entrata, in secondi.
const ENTER: f32 = 0.5;
/// Gesti generici, uno per battuta.
const GESTURES: [&str; 8] = [
    "hand_do_that",
    "agree",
    "hand_l_show",
    "head_nod",
    "palm_both_u",
    "hand_r_show",
    "consider",
    "hand_do_this",
];

/// Nome dell'animazione di un consigliere. Nei file i nomi lunghi sono tagliati.
pub fn clip(who: usize, name: &str) -> String {
    let mut full = format!("a_advisor_n_{}_{name}", LETTERS[who]);
    full.truncate(60);
    full
}

/// Le scene elencate in `advspec1.txt`: gli script le indicano per posizione. Quelle con le
/// battute si chiamano come loro: `km_01final_advisors_rock_man_g_110_120` usa i testi
/// `BW2T_SCRIPT_01FINAL_ADVISORS_ROCK_MAN_110` e `_120`.
pub fn acts(list: &str, find: impl Fn(&str) -> Option<usize>) -> Vec<AdvisorAct> {
    let names = list.lines().filter_map(|l| l.trim().strip_prefix('N'));
    let act = |name: &str| {
        let scene = name.strip_prefix("km_").map(str::to_uppercase);
        let mut lines = Vec::new();
        if let Some(scene) = scene {
            let words: Vec<&str> = scene.split('_').collect();
            let who = words.iter().rposition(|w| matches!(*w, "G" | "E"));
            if let Some(who) = who {
                let title = words[..who].join("_");
                let line = |n: &&str| find(&format!("BW2T_SCRIPT_{title}_{n}"));
                lines = words[who + 1..].iter().filter_map(line).collect();
            }
        }
        AdvisorAct {
            clip: name.to_owned(),
            lines,
            seconds: 0.0,
        }
    };
    names.map(act).collect()
}

/// Le animazioni elencate in `ctrspec29.txt`: gli script le indicano per posizione. La prima
/// lettera non serve, e il gruppo è scritto una volta sola: `=move` e `Wwalk` danno
/// `n_move_walk`.
pub fn moves(list: &str) -> Vec<String> {
    let (mut group, mut out) = ("", Vec::new());
    for line in list.lines().skip(1).map(str::trim) {
        match (line.strip_prefix('='), line.get(1..)) {
            (Some(g), _) => group = g,
            (_, Some(name)) => out.push(format!("n_{group}_{name}").to_lowercase()),
            _ => {}
        }
    }
    out
}

fn on_screen([x, y]: [f32; 2]) -> [f32; 2] {
    [(x * 2.0 - 1.0) * ASPECT, 1.0 - y * 2.0]
}

#[derive(Default)]
pub struct Stage {
    /// Quanto ciascuno è entrato, da 0 a 1.
    presence: [f32; 2],
    /// Dove si trova ciascuno, in mezze altezze dello schermo dal centro.
    spots: [[f32; 2]; 2],
    /// Battuta in corso e da quanto dura.
    line: Option<(usize, f32)>,
}

impl Stage {
    pub fn advance(&mut self, dt: f32, world: &World) {
        for (who, a) in world.advisors.both.iter().enumerate() {
            let to = a
                .spot
                .map(on_screen)
                .map_or([SIDES[who] * 0.95, -0.05], |[x, y]| {
                    // Gli script indicano anche il bordo: la figura deve restare visibile.
                    [x, y.clamp(SHARE - 1.0, 1.0 - SHARE)]
                });
            // Chi è già in scena vola al nuovo posto, chi entra ci arriva subito.
            let near = if self.presence[who] > 0.0 {
                1.0 - (-4.0 * dt).exp()
            } else {
                1.0
            };
            for (at, to) in self.spots[who].iter_mut().zip(to) {
                *at += (to - *at) * near;
            }
            let p = &mut self.presence[who];
            let step = dt / ENTER;
            *p = (*p + if a.on_stage { step } else { -step }).clamp(0.0, 1.0);
        }
        self.line = match (world.sounds.line(), self.line) {
            (Some(new), Some((old, t))) if new == old => Some((old, t + dt)),
            (new, _) => new.map(|l| (l, 0.0)),
        };
    }

    /// `seconds` è la durata di un'animazione, se esiste.
    pub fn figures(
        &self,
        world: &World,
        camera: &Camera,
        seconds: impl Fn(&str) -> Option<f32>,
    ) -> Vec<Figure> {
        let (forward, right) = (camera.forward(), camera.right());
        let up = camera.up();
        let half = DEPTH * (camera.fov / 2.0).tan();
        let now = world.motion();
        let mut out = Vec::new();
        for (who, a) in world.advisors.both.iter().enumerate() {
            let shown = self.presence[who];
            if shown <= 0.0 {
                continue;
            }
            let side = SIDES[who];
            let hover = (clip(who, "hover"), now + who as f32 * 0.7);
            let gesture = || {
                let (line, t) = self.line?;
                let mine = world.advisors.speakers.get(line) == Some(&(who as u8 + 1));
                let name = clip(who, GESTURES[line % GESTURES.len()]);
                (mine && t < seconds(&name)?).then_some((name, t))
            };
            let point = || {
                let to = match a.aim? {
                    Aim::Place(p) => p,
                    Aim::Thing(id) => world.things().get(&id)?.position,
                };
                // La sinistra del consigliere è la destra di chi guarda.
                let away = Vec3::from(to) - camera.eye;
                let left = right.dot(away) * DEPTH > side * half * forward.dot(away).max(0.1);
                Some((clip(who, if left { "point_l" } else { "point_r" }), now))
            };
            let act = || {
                let (act, since, at) = a.act?;
                let name = clip(who, &world.advisors.acts.get(act)?.clip);
                let t = world.now() - since;
                (t < seconds(&name)?).then_some((name, t, at))
            };
            // Le scene partono dal punto scelto dallo script, il resto si fa a lato.
            let (clip, time, spot, middle) = match act() {
                Some((clip, time, at)) => (clip, time, on_screen(at), SCENE),
                None => {
                    let (clip, time) = gesture().or_else(point).unwrap_or(hover);
                    (clip, time, self.spots[who], BODY)
                }
            };
            let eased = shown * shown * (3.0 - 2.0 * shown);
            let x = spot[0] + side * (1.0 - eased) * 1.6;
            let scale = 2.0 * half * SHARE / HEIGHT;
            // Il modello guarda verso di noi: la sua x va verso la nostra destra.
            let across = right * (x * half - middle[0] * scale);
            let at =
                camera.eye + forward * DEPTH + across + up * (spot[1] * half - middle[1] * scale);
            out.push(Figure {
                model: MODELS[who].to_owned(),
                clip,
                time,
                position: at.into(),
                facing: [0.0, -1.0],
                scale,
                id: None,
                person: false,
                tilt: Quat::from_mat3(&Mat3::from_cols(right, up, forward)),
                virtue: 0.0,
                rise: 1.0,
                tool: None,
                holder: None,
                fading: None,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creature_moves_are_named_after_their_group() {
        let list = "29\r\n=move\r\nCstand\r\nWwalk\r\n\r\n=cs\r\nNr_Stand_loop\r\n";
        let expected = ["n_move_stand", "n_move_walk", "n_cs_r_stand_loop"];
        assert_eq!(moves(list), expected);
    }

    #[test]
    fn scenes_find_their_lines() {
        let list = "1\r\n=_\r\nNagree\r\nNkm_01final_rock_man_g_110_120\r\nNkm_x_e_5\r\n";
        let find = |name: &str| match name {
            "BW2T_SCRIPT_01FINAL_ROCK_MAN_110" => Some(7),
            "BW2T_SCRIPT_01FINAL_ROCK_MAN_120" => Some(3),
            _ => None,
        };
        let acts = acts(list, find);
        let lines: Vec<_> = acts.iter().map(|a| a.lines.clone()).collect();
        assert_eq!(lines, [vec![], vec![7, 3], vec![]]);
        assert_eq!(acts[1].clip, "km_01final_rock_man_g_110_120");
    }
}
