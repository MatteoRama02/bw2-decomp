//! `Everything.stuff`: contenuti, indice da 268 byte per voce, offset dell'indice.

use crate::{fixed_name, u32_at, Error};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

const RECORD: usize = 268;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub offset: u32,
    pub size: u32,
    /// Data di modifica Unix.
    pub modified: u32,
}

impl Entry {
    /// Percorso relativo sicuro per l'estrazione; `None` se uscirebbe dalla cartella.
    pub fn safe_path(&self) -> Option<PathBuf> {
        let mut path = PathBuf::new();
        for part in self.name.split(['\\', '/']) {
            let bad = part.is_empty()
                || part == "."
                || part == ".."
                || part.contains(|c: char| c.is_control() || ":*?\"<>|".contains(c));
            if bad {
                return None;
            }
            path.push(part);
        }
        Some(path)
    }
}

pub struct Archive<R> {
    source: R,
    pub entries: Vec<Entry>,
}

impl<R: Read + Seek> Archive<R> {
    pub fn open(mut source: R) -> Result<Self, Error> {
        let len = source.seek(SeekFrom::End(0))?;
        let tail = len.checked_sub(4).ok_or(Error::Truncated("archivio"))?;
        source.seek(SeekFrom::Start(tail))?;
        let mut b = [0; 4];
        source.read_exact(&mut b)?;
        let index = u64::from(u32::from_le_bytes(b));
        let size = tail
            .checked_sub(index)
            .filter(|s| s % RECORD as u64 == 0)
            .ok_or_else(|| Error::Invalid("indice dell'archivio".into()))?;
        source.seek(SeekFrom::Start(index))?;
        let mut table = Vec::new();
        source.by_ref().take(size).read_to_end(&mut table)?;
        let mut entries = Vec::new();
        for r in table.as_chunks::<RECORD>().0 {
            let field = |at| u32_at(r, at).ok_or(Error::Truncated("indice"));
            let e = Entry {
                name: fixed_name(&r[..256]),
                offset: field(256)?,
                size: field(260)?,
                modified: field(264)?,
            };
            if u64::from(e.offset) + u64::from(e.size) > index {
                return Err(Error::Invalid(format!("{} esce dall'archivio", e.name)));
            }
            entries.push(e);
        }
        Ok(Self { source, entries })
    }

    pub fn read(&mut self, entry: &Entry) -> Result<Vec<u8>, Error> {
        self.source.seek(SeekFrom::Start(entry.offset.into()))?;
        let mut out = Vec::new();
        self.source
            .by_ref()
            .take(entry.size.into())
            .read_to_end(&mut out)?;
        if out.len() != entry.size as usize {
            return Err(Error::Truncated("voce dell'archivio"));
        }
        Ok(out)
    }
}
