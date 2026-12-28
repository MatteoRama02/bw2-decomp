//! `VisualEffectBinary.bin`: gli effetti visivi, ognuno un elenco di coppie nome e valore.

use crate::{u32_at, Error};
use std::collections::HashMap;

const HEADER: usize = 12;
const EFFECT: usize = 16;
const VALUE: usize = 21;

/// Valori di un effetto, per nome in minuscolo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Values(pub HashMap<String, String>);

impl Values {
    pub fn text(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(|v| v.trim())
    }

    pub fn number(&self, name: &str) -> Option<f32> {
        self.text(name)?.parse().ok()
    }
}

/// Effetti per nome in minuscolo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Effects(pub HashMap<String, Values>);

impl Effects {
    pub fn parse(b: &[u8]) -> Result<Self, Error> {
        Self::read(b).ok_or(Error::Truncated("effetti visivi"))
    }

    fn read(b: &[u8]) -> Option<Self> {
        let word = |at| Some(u32_at(b, at)? as usize);
        let string = |at: usize| {
            let rest = b.get(at..)?;
            let end = rest.iter().position(|&c| c == 0)?;
            Some(String::from_utf8_lossy(&rest[..end]).into_owned())
        };
        let mut effects = HashMap::new();
        for i in 0..word(8)? {
            // Impronta del nome, nome, numero di valori, posizione dei valori.
            let at = HEADER.checked_add(i.checked_mul(EFFECT)?)?;
            let (name, count, start) = (word(at + 4)?, word(at + 8)?, word(at + 12)?);
            let mut values = HashMap::new();
            for k in 0..count {
                // Impronta, nome e valore come testo; seguono lo stesso valore già convertito.
                let at = start.checked_add(k.checked_mul(VALUE)?)?;
                let key = string(word(at + 4)?)?.trim().to_lowercase();
                values.insert(key, string(word(at + 8)?)?);
            }
            effects.insert(string(name)?.to_lowercase(), Values(values));
        }
        Some(Self(effects))
    }

    pub fn get(&self, name: &str) -> Option<&Values> {
        self.0.get(&name.trim().to_lowercase())
    }
}
