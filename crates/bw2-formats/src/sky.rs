//! Cieli dei miracoli: file `.sky` di 596 byte.
//!
//! Il significato dei campi è dedotto dai valori: tre colori e due luci con la loro direzione.

use crate::Error;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sky {
    /// Colore del cielo e della foschia.
    pub haze: [f32; 3],
    pub ambient: [f32; 3],
    pub light: [f32; 3],
    /// Da dove arriva la luce.
    pub from: [f32; 3],
}

pub fn parse(b: &[u8]) -> Result<Sky, Error> {
    if b.len() != 596 {
        return Err(Error::Truncated("cielo"));
    }
    let number = |at: usize| f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let three = |at| [number(at), number(at + 4), number(at + 8)];
    let sky = Sky {
        haze: three(0x54),
        ambient: three(0xa8),
        light: three(0xb4),
        from: three(0xc0).map(|v| -v),
    };
    let mut all = [sky.haze, sky.ambient, sky.light, sky.from]
        .into_iter()
        .flatten();
    if !all.all(|v| v.is_finite() && v.abs() <= 100.0) {
        return Err(Error::Invalid("cielo: numero fuori misura".into()));
    }
    Ok(sky)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_and_light_are_read() {
        let mut b = [0; 596];
        for (at, v) in [(0x54, 0.5_f32), (0xac, 0.25), (0xb4, 0.75), (0xc4, -0.3)] {
            b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        let s = parse(&b).unwrap();
        assert_eq!(
            (s.haze[0], s.ambient[1], s.light[0], s.from[1]),
            (0.5, 0.25, 0.75, 0.3)
        );
        assert!(parse(&b[1..]).is_err());
        b[0x54..0x58].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(parse(&b).is_err());
    }
}
