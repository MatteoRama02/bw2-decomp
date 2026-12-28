//! Obiettivi mostrati a chi gioca.
//!
//! Il primo valore di ogni funzione è il giocatore: qui ce n'è uno solo.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Default)]
struct Objective {
    /// Riga dei testi del gioco.
    line: Option<usize>,
    value: Option<i32>,
    current: f32,
    parent: Option<u32>,
    shown: bool,
}

/// Una voce dell'elenco, con il numero di rientri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub depth: usize,
    pub line: usize,
    /// Numero da mettere nel testo al posto di `%i` o `%d`.
    pub value: Option<i32>,
    pub done: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Objectives(BTreeMap<u32, Objective>);

impl Objectives {
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    pub(crate) fn reset(&mut self, id: u32) {
        self.0.remove(&id);
    }

    pub(crate) fn show(&mut self, id: u32, shown: bool) {
        if shown || self.0.contains_key(&id) {
            let o = self.0.entry(id).or_default();
            // Uno stesso numero serve per più compiti, uno dopo l'altro.
            if shown && !o.shown {
                o.current = 0.0;
            }
            o.shown = shown;
        }
    }

    /// Un valore negativo vuol dire che il testo non contiene numeri.
    pub(crate) fn describe(&mut self, id: u32, line: usize, value: f32) {
        let o = self.0.entry(id).or_default();
        o.line = Some(line);
        o.value = (value >= 0.0).then_some(value as i32);
    }

    /// Un obiettivo è raggiunto quando il suo valore arriva a 1.
    pub(crate) fn progress(&mut self, id: u32, current: f32) {
        self.0.entry(id).or_default().current = current;
    }

    pub(crate) fn met(&self, id: u32) -> bool {
        self.0.get(&id).is_some_and(|o| o.current >= 1.0)
    }

    pub(crate) fn nest(&mut self, id: u32, parent: u32) {
        self.0.entry(id).or_default().parent = Some(parent);
    }

    /// Voci visibili, ciascuna seguita da quelle che ne fanno parte.
    pub fn entries(&self) -> Vec<Entry> {
        let mut out = Vec::new();
        let known = |p: &u32| self.0.contains_key(p);
        for (&id, o) in &self.0 {
            if o.parent.as_ref().is_none_or(|p| !known(p)) {
                self.add(id, 0, &mut out);
            }
        }
        out
    }

    fn add(&self, id: u32, depth: usize, out: &mut Vec<Entry>) {
        // Un giro di obiettivi l'uno dentro l'altro non deve bloccare il gioco.
        if depth > 8 {
            return;
        }
        let o = &self.0[&id];
        let at = out.len();
        let visible = o.line.filter(|_| o.shown);
        if let Some(line) = visible {
            out.push(Entry {
                depth,
                line,
                value: o.value,
                done: o.current >= 1.0,
            });
        }
        let first = out.len();
        let inside = depth + usize::from(visible.is_some());
        for (&child, c) in &self.0 {
            if c.parent == Some(id) && child != id {
                self.add(child, inside, out);
            }
        }
        // Chi ne raccoglie altri è raggiunto insieme a loro.
        if visible.is_some() && out.len() > first && out[first..].iter().all(|e| e.done) {
            out[at].done = true;
        }
    }
}
