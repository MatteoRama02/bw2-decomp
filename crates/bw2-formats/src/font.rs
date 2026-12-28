//! Caratteri del gioco: `.met` contiene le misure, `.fnt` i disegni in bianco e nero.

use crate::Error;
use std::collections::HashMap;

/// Altezza, nome del carattere e numero di segni.
const HEADER: usize = 264;
const RECORD: usize = 28;

#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    pub width: usize,
    /// Un byte per pixel, 0 oppure 1, riga per riga.
    pub pixels: Vec<u8>,
    /// Spazio prima del disegno.
    pub before: f32,
    /// Spazio totale occupato sulla riga.
    pub advance: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Font {
    pub height: usize,
    pub glyphs: HashMap<u16, Glyph>,
}

/// I pixel sono tratti alternati, vuoto e pieno; 255 annuncia una lunghezza a 16 bit.
fn unpack(data: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut pixels = Vec::new();
    let (mut bytes, mut colour) = (data.iter(), 0);
    while let Some(&b) = bytes.next() {
        let run = match b {
            255 => usize::from(u16::from_le_bytes([*bytes.next()?, *bytes.next()?])),
            b => b.into(),
        };
        if pixels.len() + run > size {
            return None;
        }
        pixels.resize(pixels.len() + run, colour);
        colour ^= 1;
    }
    (pixels.len() == size).then_some(pixels)
}

impl Font {
    pub fn parse(metrics: &[u8], drawings: &[u8]) -> Result<Self, Error> {
        Self::read(metrics, drawings).ok_or_else(|| Error::Invalid("carattere".into()))
    }

    fn read(metrics: &[u8], drawings: &[u8]) -> Option<Self> {
        let word = |at: usize| Some(u32::from_le_bytes(*metrics.get(at..)?.first_chunk()?));
        let height = word(0)? as usize;
        let count = word(HEADER - 4)? as usize;
        if height == 0 || height > 1024 {
            return None;
        }
        let records = metrics.get(HEADER..)?.as_chunks::<RECORD>().0;
        let mut glyphs = HashMap::new();
        for i in 0..records.get(..count)?.len() {
            let at = HEADER + i * RECORD;
            let (code, width) = (word(at)? as u16, (word(at)? >> 16) as usize);
            let real = |at| word(at).map(f32::from_bits);
            let (before, body, after) = (real(at + 8)?, real(at + 12)?, real(at + 16)?);
            let start = word(at + 20)? as usize;
            let end = start.checked_add(word(at + 24)? as usize)?;
            let glyph = Glyph {
                width,
                pixels: unpack(drawings.get(start..end)?, width * height)?,
                before,
                advance: before + body + after,
            };
            glyphs.insert(code, glyph);
        }
        Some(Self { height, glyphs })
    }

    fn glyph(&self, c: char) -> Option<&Glyph> {
        self.glyphs.get(&u16::try_from(u32::from(c)).ok()?)
    }

    /// Lunghezza di una riga, in pixel del carattere.
    pub fn measure(&self, text: &str) -> f32 {
        let glyphs = text.chars().filter_map(|c| self.glyph(c));
        glyphs.map(|g| g.advance).sum()
    }

    /// Divide un testo in righe non più lunghe di `width`, senza spezzare le parole.
    pub fn wrap(&self, text: &str, width: f32) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for paragraph in text.lines() {
            let mut line = String::new();
            for word in paragraph.split_whitespace() {
                let longer = format!("{line}{}{word}", if line.is_empty() { "" } else { " " });
                if !line.is_empty() && self.measure(&longer) > width {
                    lines.push(std::mem::replace(&mut line, word.to_owned()));
                } else {
                    line = longer;
                }
            }
            if !line.is_empty() {
                lines.push(line);
            }
        }
        lines
    }

    /// Disegna righe, centrate o allineate a sinistra: larghezza, altezza e un byte per pixel, 0 oppure 1.
    pub fn draw(&self, lines: &[String], centred: bool) -> (usize, usize, Vec<u8>) {
        let widths = lines.iter().map(|l| self.measure(l));
        let width = widths.fold(0.0, f32::max).ceil() as usize + self.height;
        let height = lines.len() * self.height;
        let mut out = vec![0; width * height];
        for (row, line) in lines.iter().enumerate() {
            let mut pen = if centred {
                (width as f32 - self.measure(line)) / 2.0
            } else {
                self.height as f32 / 2.0
            };
            for g in line.chars().filter_map(|c| self.glyph(c)) {
                let left = (pen + g.before).round().max(0.0) as usize;
                for (y, pixels) in g.pixels.chunks_exact(g.width.max(1)).enumerate() {
                    let start = (row * self.height + y) * width;
                    for (x, &p) in pixels.iter().enumerate() {
                        if left + x < width {
                            out[start + left + x] |= p;
                        }
                    }
                }
                pen += g.advance;
            }
        }
        (width, height, out)
    }
}
