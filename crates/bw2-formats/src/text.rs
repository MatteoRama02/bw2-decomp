//! `bw2text.bin`: i testi del gioco in una lingua. Gli script li indicano per posizione.

use crate::{u32_at, Error};

const RECORD: usize = 21;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Anche il nome della voce registrata, se esiste.
    pub name: String,
    pub text: String,
    pub speaker: String,
}

pub fn parse(b: &[u8]) -> Result<Vec<Line>, Error> {
    let field = |at| u32_at(b, at).ok_or(Error::Truncated("testi"));
    let (start, count) = (field(8)? as usize, field(12)? as usize);
    if count.saturating_mul(RECORD).saturating_add(start) > b.len() {
        return Err(Error::Truncated("testi"));
    }
    let ascii = |at: u32| b.get(at as usize..).map(crate::fixed_name);
    let wide = |at: u32| {
        let units = b.get(at as usize..)?.as_chunks::<2>().0;
        let units: Vec<u16> = units
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .take_while(|&c| c != 0)
            .collect();
        Some(String::from_utf16_lossy(&units))
    };
    (0..count)
        .map(|i| {
            let at = start + i * RECORD;
            // Chiave di ricerca, nome, testo, testo alternativo, chi parla.
            let (name, text, speaker) = (field(at + 4)?, field(at + 8)?, field(at + 16)?);
            let line = ascii(name).zip(wide(text)).zip(ascii(speaker));
            let ((name, text), speaker) = line.ok_or(Error::Truncated("testi"))?;
            Ok(Line {
                name,
                text,
                speaker,
            })
        })
        .collect()
}
