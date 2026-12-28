//! Banche di suoni `.lug`: campioni WAV e i nomi con cui il gioco li chiama.

use crate::{u32_at, Error};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};

const RECORD: usize = 652;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    offset: u64,
    size: u32,
    pub seconds: f32,
}

pub struct Bank<R> {
    source: R,
    /// Il numero di un campione nel gioco parte da 1; alcuni posti sono vuoti.
    pub samples: Vec<Option<Sample>>,
    /// Nome in minuscolo e posizione dei campioni fra cui scegliere.
    pub names: HashMap<String, Vec<usize>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coding {
    Pcm16,
    /// MPEG audio, livello 2.
    Mpeg,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Wave<'a> {
    pub coding: Coding,
    pub channels: u16,
    pub rate: u32,
    pub data: &'a [u8],
}

impl<R: Read + Seek> Bank<R> {
    /// Legge le tabelle; i campioni restano sul disco fino a [`Bank::read`].
    pub fn open(mut source: R) -> Result<Self, Error> {
        let end = source.seek(SeekFrom::End(0))?;
        source.seek(SeekFrom::Start(0))?;
        let mut magic = [0; 8];
        source.read_exact(&mut magic)?;
        if &magic != b"LiOnHeAd" {
            return Err(Error::Invalid("non è un file LiOnHeAd".into()));
        }
        let (mut waves, mut table, mut criteria) = (None, Vec::new(), Vec::new());
        let mut at = 8u64;
        while at + 36 <= end {
            source.seek(SeekFrom::Start(at))?;
            let mut header = [0; 36];
            source.read_exact(&mut header)?;
            let size = u64::from(u32_at(&header, 32).unwrap_or(0));
            let start = at + 36;
            if start + size > end {
                return Err(Error::Truncated("blocco di suoni"));
            }
            let mut take = |out: &mut Vec<u8>| source.by_ref().take(size).read_to_end(out);
            match crate::fixed_name(&header[..32]).as_str() {
                "LHAudioWaveData" => waves = Some((start, size)),
                "LHAudioBankSampleTable" => drop(take(&mut table)?),
                "LHAudioBankCriteiaInfo" => drop(take(&mut criteria)?),
                _ => {}
            }
            at = start + size;
        }
        let (start, size) = waves.ok_or(Error::Truncated("campioni"))?;
        let mut samples = Vec::new();
        for r in table.get(4..).unwrap_or_default().as_chunks::<RECORD>().0 {
            let field = |at| u32_at(r, at).unwrap_or(0);
            let (length, offset, speed) = (field(268), u64::from(field(272)), field(300));
            if offset + u64::from(length) > size {
                return Err(Error::Truncated("campione"));
            }
            samples.push((length > 0).then(|| Sample {
                offset: start + offset,
                size: length,
                seconds: length as f32 / speed.max(1) as f32,
            }));
        }
        let names = parse_names(&criteria, &samples).ok_or(Error::Truncated("nomi dei suoni"))?;
        Ok(Self {
            source,
            samples,
            names,
        })
    }

    pub fn read(&mut self, sample: Sample) -> Result<Vec<u8>, Error> {
        self.source.seek(SeekFrom::Start(sample.offset))?;
        let mut out = Vec::new();
        self.source
            .by_ref()
            .take(sample.size.into())
            .read_to_end(&mut out)?;
        Ok(out)
    }
}

fn parse_names(b: &[u8], samples: &[Option<Sample>]) -> Option<HashMap<String, Vec<usize>>> {
    let (count, mut at) = (u32_at(b, 0)?, 4);
    let mut names = HashMap::new();
    for _ in 0..count {
        let length = u32_at(b, at)? as usize;
        let name = b.get(at + 4..(at + 4).checked_add(length)?)?;
        at += 4 + length;
        let ids = u32_at(b, at)? as usize;
        at += 4;
        let mut found = Vec::new();
        for _ in 0..ids {
            let index = (u32_at(b, at)? as usize).wrapping_sub(1);
            at += 4;
            if samples.get(index).is_some_and(Option::is_some) {
                found.push(index);
            }
        }
        if !found.is_empty() {
            names.insert(crate::fixed_name(name).to_lowercase(), found);
        }
    }
    Some(names)
}

impl<'a> Wave<'a> {
    pub fn parse(b: &'a [u8]) -> Result<Self, Error> {
        if b.get(..4) != Some(b"RIFF") || b.get(8..12) != Some(b"WAVE") {
            return Err(Error::Invalid("non è un file WAV".into()));
        }
        let (mut at, mut format) = (12, None);
        while let (Some(id), Some(size)) = (b.get(at..at + 4), u32_at(b, at + 4)) {
            let body = &b[at + 8..];
            let body = &body[..body.len().min(size as usize)];
            let short = |at: usize| Some(u16::from_le_bytes([*body.get(at)?, *body.get(at + 1)?]));
            if id == b"fmt " {
                let coding = match (short(0), short(14)) {
                    (Some(1), Some(16)) => Coding::Pcm16,
                    (Some(0x50), _) => Coding::Mpeg,
                    other => return Err(Error::Invalid(format!("codifica audio {other:?}"))),
                };
                let channels = short(2).filter(|&c| c > 0);
                let rate = u32_at(body, 4).filter(|&r| r > 0);
                format = Some((coding, channels.zip(rate).ok_or(Error::Truncated("WAV"))?));
            } else if id == b"data" {
                let (coding, (channels, rate)) = format.ok_or(Error::Truncated("WAV"))?;
                return Ok(Self {
                    coding,
                    channels,
                    rate,
                    data: body,
                });
            }
            at = at.saturating_add(8 + (size as usize).next_multiple_of(2));
        }
        Err(Error::Truncated("WAV"))
    }
}
