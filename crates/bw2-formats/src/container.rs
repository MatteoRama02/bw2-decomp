//! Contenitore `LiOnHeAd`: blocchi con nome (32 byte), dimensione e contenuto.

use crate::{fixed_name, u32_at, Error};

pub const MAGIC: &[u8; 8] = b"LiOnHeAd";

#[derive(Debug, Clone)]
pub struct Block<'a> {
    pub name: String,
    pub data: &'a [u8],
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Block<'_>>, Error> {
    if !bytes.starts_with(MAGIC) {
        return Err(Error::Invalid("firma LiOnHeAd assente".into()));
    }
    let (mut p, mut out) = (MAGIC.len(), Vec::new());
    while p < bytes.len() {
        let eof = Error::Truncated("blocco LiOnHeAd");
        let size = u32_at(bytes, p + 32).ok_or(Error::Truncated("blocco LiOnHeAd"))? as usize;
        let start = p + 36;
        let end = start
            .checked_add(size)
            .filter(|&e| e <= bytes.len())
            .ok_or(eof)?;
        out.push(Block {
            name: fixed_name(&bytes[p..p + 32]),
            data: &bytes[start..end],
        });
        p = end;
    }
    Ok(out)
}
