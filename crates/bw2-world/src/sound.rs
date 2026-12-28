//! Musica, voci e suoni chiesti dagli script. Chi ascolta svuota `queue` a ogni passo.

use std::collections::{HashMap, VecDeque};

/// Durata di una battuta di cui non si conosce la voce.
const LINE_SECONDS: f32 = 4.5;

#[derive(Debug, Clone, PartialEq)]
pub enum Sound {
    Music {
        name: String,
        looped: bool,
    },
    StopMusic {
        fade: f32,
    },
    /// Posizione della battuta fra i testi del gioco.
    Speech {
        line: usize,
    },
    StopSpeech,
    Effect {
        name: String,
        distance: f32,
        looped: bool,
        /// Velocità di riproduzione: sopra 1 è più acuto.
        pitch: f32,
    },
    StopEffect {
        name: String,
    },
}

#[derive(Debug, Default)]
pub struct Sounds {
    pub queue: Vec<Sound>,
    /// Durata di ogni battuta, nell'ordine dei testi.
    pub lines: Vec<f32>,
    /// Durata dei suoni, per nome in minuscolo.
    pub lengths: HashMap<String, f32>,
    /// Istanti notevoli delle musiche, in secondi, per nome della musica e poi dell'istante.
    pub cues: HashMap<String, HashMap<String, f32>>,
    waiting: VecDeque<usize>,
    current: Option<usize>,
    left: f32,
    effects: HashMap<String, f32>,
}

impl Sounds {
    pub(crate) fn say(&mut self, line: usize) {
        self.waiting.push_back(line);
        self.next_line();
    }

    /// Le battute non si sovrappongono: ognuna aspetta la precedente.
    fn next_line(&mut self) {
        if self.left <= 0.0 {
            self.current = self.waiting.pop_front();
            if let Some(line) = self.current {
                self.left = self.lines.get(line).copied().unwrap_or(LINE_SECONDS);
                self.queue.push(Sound::Speech { line });
            }
        }
    }

    /// Battuta che si sta sentendo.
    pub fn line(&self) -> Option<usize> {
        self.current
    }

    pub(crate) fn cue(&self, music: &str, name: &str) -> f32 {
        let cue = self.cues.get(music.trim()).and_then(|m| m.get(name));
        cue.copied().unwrap_or(0.0)
    }

    pub(crate) fn speaking(&self) -> bool {
        self.left > 0.0
    }

    pub(crate) fn hush(&mut self) {
        self.waiting.clear();
        self.current = None;
        self.left = 0.0;
        self.queue.push(Sound::StopSpeech);
    }

    pub(crate) fn effect(&mut self, name: String, distance: f32, looped: bool, pitch: f32) {
        let length = if looped {
            f32::INFINITY
        } else {
            self.lengths.get(&name).copied().unwrap_or(0.0)
        };
        self.effects.insert(name.clone(), length);
        self.queue.push(Sound::Effect {
            name,
            distance,
            looped,
            pitch,
        });
    }

    pub(crate) fn stop(&mut self, name: String) {
        self.effects.remove(&name);
        self.queue.push(Sound::StopEffect { name });
    }

    pub(crate) fn playing(&self, name: &str) -> bool {
        self.effects.contains_key(name)
    }

    pub(crate) fn advance(&mut self, dt: f32) {
        self.effects.retain(|_, left| {
            *left -= dt;
            *left > 0.0
        });
        self.left -= dt;
        self.next_line();
    }
}
