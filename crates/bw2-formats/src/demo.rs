//! Dimostrazioni della mano: file `.hnd`, un fotogramma ogni 124 byte.

use crate::Error;

const FRAME: usize = 124;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Secondi dall'inizio.
    pub time: f32,
    pub hand: [f32; 3],
    /// Puntatore, da 0 a 1 con y verso il basso.
    pub pointer: [f32; 2],
    pub eye: [f32; 3],
    /// Punto osservato.
    pub focus: [f32; 3],
}

pub fn parse(b: &[u8]) -> Result<Vec<Frame>, Error> {
    let (frames, rest) = b.as_chunks::<FRAME>();
    if frames.is_empty() || !rest.is_empty() {
        return Err(Error::Truncated("dimostrazione della mano"));
    }
    let word = |f: &[u8], i: usize| [f[i * 4], f[i * 4 + 1], f[i * 4 + 2], f[i * 4 + 3]];
    let start = u32::from_le_bytes(word(b, 25));
    let frame = |f: &[u8; FRAME]| {
        let number = |i| f32::from_le_bytes(word(f, i));
        let point = |i| [number(i), number(i + 1), number(i + 2)];
        let ticks = u32::from_le_bytes(word(f, 25));
        let frame = Frame {
            time: (i64::from(ticks) - i64::from(start)) as f32 / 1000.0,
            hand: point(1),
            pointer: [number(14), number(15)],
            eye: point(16),
            focus: point(19),
        };
        let mut all = frame.hand.iter().chain(&frame.eye).chain(&frame.focus);
        all.all(|v| v.is_finite())
            .then_some(frame)
            .ok_or_else(|| Error::Invalid("dimostrazione della mano: numero non valido".into()))
    };
    let frames = frames.iter().map(frame).collect::<Result<Vec<_>, _>>()?;
    if frames.windows(2).any(|w| w[1].time < w[0].time) {
        return Err(Error::Invalid(
            "dimostrazione della mano: tempo all'indietro".into(),
        ));
    }
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ticks: u32, x: f32) -> Vec<u8> {
        let mut words = [[0; 4]; FRAME / 4];
        words[1] = x.to_le_bytes();
        words[14] = 0.25f32.to_le_bytes();
        words[18] = 7.0f32.to_le_bytes();
        words[25] = ticks.to_le_bytes();
        words.concat()
    }

    #[test]
    fn time_starts_from_the_first_frame() {
        let frames = parse(&[frame(5000, 1.0), frame(5250, 2.0)].concat()).unwrap();
        assert_eq!((frames[0].time, frames[1].time), (0.0, 0.25));
        assert_eq!(frames[1].hand[0], 2.0);
        assert_eq!((frames[0].pointer[0], frames[0].eye[2]), (0.25, 7.0));
    }

    #[test]
    fn broken_files_are_refused() {
        assert!(parse(&[]).is_err());
        assert!(parse(&[0; 130]).is_err());
        assert!(parse(&frame(0, f32::NAN)).is_err());
        assert!(parse(&[frame(9, 0.0), frame(3, 0.0)].concat()).is_err());
    }
}
