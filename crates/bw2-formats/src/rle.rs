//! RLE dei terreni: due elementi uguali di fila sono seguiti dalla lunghezza
//! totale della sequenza (u8 >= 2, oppure 0 + u16, oppure 1 + u32).

use crate::{u32_at, Error};

/// Decomprime `count` elementi da `size` byte. Primo byte 0 = dati grezzi, 1 = RLE.
pub fn decode(data: &[u8], size: usize, count: usize) -> Result<Vec<u8>, Error> {
    let eof = || Error::Truncated("mappa RLE");
    let total = count
        .checked_mul(size)
        .filter(|_| size > 0)
        .ok_or_else(eof)?;
    match data.first() {
        Some(0) if data.len() == total + 1 => return Ok(data[1..].to_vec()),
        Some(1) => {}
        _ => return Err(Error::Invalid("intestazione RLE".into())),
    }
    let declared = u32_at(data, 1).ok_or_else(eof)? as usize;
    if declared != count {
        return Err(Error::Invalid(format!(
            "{declared} elementi, attesi {count}"
        )));
    }
    let mut out = Vec::with_capacity(total);
    let (mut p, mut prev) = (5, None);
    while out.len() < total {
        let item = data.get(p..p + size).ok_or_else(eof)?;
        p += size;
        out.extend_from_slice(item);
        if prev != Some(item) {
            prev = Some(item);
            continue;
        }
        let run = match *data.get(p).ok_or_else(eof)? {
            0 => {
                let b = data.get(p + 1..p + 3).ok_or_else(eof)?;
                p += 3;
                usize::from(u16::from_le_bytes([b[0], b[1]]))
            }
            1 => {
                let n = u32_at(data, p + 1).ok_or_else(eof)? as usize;
                p += 5;
                n
            }
            n => {
                p += 1;
                usize::from(n)
            }
        };
        let extra = run
            .checked_sub(2)
            .ok_or_else(|| Error::Invalid("sequenza RLE < 2".into()))?;
        if extra > (total - out.len()) / size {
            return Err(Error::Invalid("sequenza RLE oltre la fine".into()));
        }
        for _ in 0..extra {
            out.extend_from_slice(item);
        }
        prev = None;
    }
    if p != data.len() {
        return Err(Error::Invalid(format!(
            "{} byte RLE in eccesso",
            data.len() - p
        )));
    }
    Ok(out)
}
