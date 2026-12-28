//! Librerie di animazioni `.al`.
//!
//! Ogni osso ha una rotazione e uno spostamento che lo muovono rispetto al genitore,
//! attorno al proprio giunto e nello spazio del modello: a riposo sono entrambi nulli.
//! I fotogrammi dopo il primo contengono solo le ossa che si muovono, indicate da due
//! maschere: tre interi per la rotazione (il quarto valore si ricava), tre per lo spostamento.

use crate::{fixed_name, u32_at, Error};

const MAGIC: u32 = 0xFEC;
/// Voce dell'indice: descrizione dell'animazione (144 byte) e posizione dei dati.
const ENTRY: usize = 148;
const HEADER: usize = 144;

/// Prime tre righe di una matrice 4×4 che moltiplica vettori colonna.
pub type Matrix = [[f32; 4]; 3];
pub const IDENTITY: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

/// Le ossa di chi ha `unrest` sono riflesse rispetto ai fotogrammi: y e z si scambiano.
const MIRROR: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
];

#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    pub rotation: [f32; 4],
    pub shift: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub name: String,
    /// Fotogrammi al secondo.
    pub rate: f32,
    pub frames: usize,
    /// Strada percorsa in un ciclo, per camminate e corse.
    pub distance: f32,
    /// Osso che porta in giro tutto il corpo, e quanto avanza in un ciclo: qui viene tolto,
    /// perché a spostare chi cammina ci pensa il gioco.
    drift: Option<(usize, [f32; 3])>,
    pub cyclic: bool,
    first: Vec<Key>,
    rotating: Vec<usize>,
    shifting: Vec<usize>,
    scale: [f32; 3],
    keys: Vec<i16>,
}

#[derive(Debug, Clone)]
pub struct Library {
    pub bones: Vec<Bone>,
    pub clips: Vec<Clip>,
    /// Dal modello allo spazio di ogni osso a riposo. Se c'è, i fotogrammi contengono la posa
    /// intera di ogni osso rispetto al padre.
    pub unrest: Vec<Matrix>,
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&self, at: usize, size: usize) -> Result<&'a [u8], Error> {
        at.checked_add(size)
            .and_then(|end| self.0.get(at..end))
            .ok_or(Error::Truncated("animazione"))
    }
    fn u(&self, at: usize) -> Result<usize, Error> {
        u32_at(self.0, at)
            .map(|v| v as usize)
            .ok_or(Error::Truncated("animazione"))
    }
    fn f<const N: usize>(&self, at: usize) -> Result<[f32; N], Error> {
        let b = self.bytes(at, N * 4)?;
        Ok(std::array::from_fn(|i| {
            f32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]])
        }))
    }
    /// Ossa indicate da una maschera di 128 bit.
    fn mask(&self, at: usize, bones: usize, expected: usize) -> Result<Vec<usize>, Error> {
        let b = self.bytes(at, 16)?;
        let set: Vec<usize> = (0..128).filter(|i| b[i / 8] >> (i % 8) & 1 == 1).collect();
        if set.len() != expected || set.last().is_some_and(|&i| i >= bones) {
            return Err(Error::Invalid("ossa animate".into()));
        }
        Ok(set)
    }
}

impl Library {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let r = Reader(bytes);
        if r.u(0)? as u32 != MAGIC {
            return Err(Error::Invalid("libreria di animazioni".into()));
        }
        let (index, count, bone_count) = (r.u(72)?.saturating_add(96), r.u(84)?, r.u(96)?);
        let mut bones = Vec::new();
        for i in 0..bone_count {
            let b = r.bytes(104 + i * 36, 36)?;
            bones.push(Bone {
                name: fixed_name(&b[..32]),
                parent: u32_at(b, 32)
                    .map(|p| p as usize)
                    .filter(|&p| p < bone_count && p != i),
            });
        }
        let clips = (0..count)
            .map(|i| Clip::parse(&r, index.saturating_add(i * ENTRY), bone_count))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            bones,
            clips,
            unrest: Vec::new(),
        })
    }

    /// Matrici che portano i vertici dalla posa di riposo a quella dell'istante `time`.
    pub fn pose(&self, clip: &Clip, time: f32) -> Vec<Matrix> {
        let keys = clip.sample(time);
        let mut local: Vec<Matrix> = keys.iter().map(matrix).collect();
        if !self.unrest.is_empty() {
            for (m, _) in local
                .iter_mut()
                .zip(&self.bones)
                .filter(|(_, b)| b.parent.is_none())
            {
                *m = multiply(m, &MIRROR);
            }
        }
        (0..self.bones.len())
            .map(|i| {
                let mut m = local[i];
                let mut at = i;
                // Un file rovinato potrebbe contenere un ciclo: mai più passi delle ossa.
                for _ in 0..self.bones.len() {
                    let Some(parent) = self.bones[at].parent else {
                        break;
                    };
                    m = multiply(&local[parent], &m);
                    at = parent;
                }
                match self.unrest.get(i) {
                    Some(rest) => multiply(&m, rest),
                    None => m,
                }
            })
            .collect()
    }
}

impl Clip {
    fn parse(r: &Reader, entry: usize, bone_count: usize) -> Result<Self, Error> {
        Self::at(r, r.u(entry.saturating_add(HEADER))?, bone_count)
    }

    pub(crate) fn read(bytes: &[u8], start: usize, bone_count: usize) -> Result<Self, Error> {
        Self::at(&Reader(bytes), start, bone_count)
    }

    fn at(r: &Reader, start: usize, bone_count: usize) -> Result<Self, Error> {
        let head = r.bytes(start, HEADER)?;
        let u = |at| u32_at(head, at).map_or(0, |v| v as usize);
        let [rate, _duration, distance] = r.f(start + 104)?;
        let (strings, table, events, bones, frames) = (u(76), u(80), u(92), u(96), u(100));
        if u(72) != 3 || bones != bone_count || frames == 0 || rate.is_nan() || rate <= 0.0 {
            return Err(Error::Invalid("animazione".into()));
        }
        // Prima ci sono gli eventi (suoni dei passi e simili), un blocco facoltativo e una
        // tabella per fotogramma: qui non servono.
        let at = start + HEADER + events.saturating_mul(72).saturating_add(strings);
        let at = at
            .saturating_add(16)
            .saturating_add(r.u(at)?)
            .saturating_add(table);
        let (rotating, shifting) = (r.u(at)?, r.u(at + 4)?);
        let rotating = r.mask(at + 8, bones, rotating)?;
        let shifting = r.mask(at + 24, bones, shifting)?;
        let scale = r.f(at + 40)?;
        let (rotations, shifts) = (at + 64, at + 64 + bones * 16);
        let mut first = Vec::new();
        for i in 0..bones {
            first.push(Key {
                rotation: r.f(rotations + i * 16)?,
                shift: r.f(shifts + i * 12)?,
            });
        }
        let size = (frames - 1).saturating_mul((rotating.len() + shifting.len()) * 6);
        let keys = r.bytes(shifts + bones * 12, size)?;
        Ok(Self {
            name: short_name(&fixed_name(&head[8..72])),
            rate,
            frames,
            distance,
            drift: None,
            cyclic: head[116] != 0,
            first,
            rotating,
            shifting,
            scale,
            keys: keys
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b))
                .collect(),
        })
    }

    /// Se l'ultimo fotogramma è uguale al primo ne fa un ciclo. Il corpo, che dipende
    /// dall'osso `root`, può trovarsi più avanti: è la strada percorsa.
    pub(crate) fn close(&mut self, root: usize) {
        let last = self.frame(self.frames - 1);
        let mut pairs = self.first.iter().zip(&last).enumerate();
        self.cyclic = self.frames > 1
            && pairs.all(|(bone, (a, b))| {
                let dot: f32 = (0..4).map(|i| a.rotation[i] * b.rotation[i]).sum();
                let still = |i: usize| (a.shift[i] - b.shift[i]).abs() < 0.5;
                dot.abs() > 0.97 && (0..3).all(|i| still(i) || (bone == root && i != 1))
            });
        if let (true, Some(a), Some(b)) = (self.cyclic, self.first.get(root), last.get(root)) {
            let drift = [b.shift[0] - a.shift[0], 0.0, b.shift[2] - a.shift[2]];
            self.distance = drift[0].hypot(drift[2]);
            self.drift = Some((root, drift));
        }
    }

    /// Durata di un ciclo in secondi.
    pub fn seconds(&self) -> f32 {
        self.frames as f32 / self.rate
    }

    /// Movimento di ogni osso all'istante `time`: i cicli ripartono, le altre si fermano alla fine.
    pub fn sample(&self, time: f32) -> Vec<Key> {
        let frame = time.max(0.0) * self.rate;
        let last = self.frames - 1;
        let (a, b, k) = if self.cyclic {
            let frame = frame % self.frames as f32;
            let a = (frame as usize).min(last);
            (a, (a + 1) % self.frames, frame.fract())
        } else {
            let a = (frame as usize).min(last);
            (
                a,
                (a + 1).min(last),
                if a == last { 0.0 } else { frame.fract() },
            )
        };
        let (mut from, to) = (self.frame(a), self.frame(b));
        for (p, q) in from.iter_mut().zip(to) {
            let dot: f32 = (0..4).map(|i| p.rotation[i] * q.rotation[i]).sum();
            let sign = if dot < 0.0 { -1.0 } else { 1.0 };
            let mixed: [f32; 4] =
                std::array::from_fn(|i| p.rotation[i] * (1.0 - k) + q.rotation[i] * sign * k);
            let length = mixed.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
            p.rotation = mixed.map(|v| v / length);
            p.shift = std::array::from_fn(|i| p.shift[i] * (1.0 - k) + q.shift[i] * k);
        }
        from
    }

    fn frame(&self, n: usize) -> Vec<Key> {
        let mut keys = self.first.clone();
        let size = (self.rotating.len() + self.shifting.len()) * 3;
        let Some(raw) = n
            .checked_sub(1)
            .and_then(|n| self.keys.get(n * size..(n + 1) * size))
        else {
            return keys;
        };
        let (rotations, shifts) = raw.split_at(self.rotating.len() * 3);
        let unit = |v: i16| f32::from(v) / 32767.0;
        for (&bone, v) in self.rotating.iter().zip(rotations.as_chunks::<3>().0) {
            let [x, y, z] = v.map(unit);
            let w = (1.0 - x * x - y * y - z * z).max(0.0).sqrt();
            keys[bone].rotation = [x, y, z, w];
        }
        for (&bone, v) in self.shifting.iter().zip(shifts.as_chunks::<3>().0) {
            for i in 0..3 {
                keys[bone].shift[i] += (unit(v[i]) * 2.0 - 1.0) * self.scale[i];
            }
        }
        if let Some((root, drift)) = self.drift {
            let k = n as f32 / (self.frames - 1) as f32;
            for (v, d) in keys[root].shift.iter_mut().zip(drift) {
                *v -= d * k;
            }
        }
        keys
    }
}

/// Toglie cartella ed estensione, che non tutti gli archivi hanno.
fn short_name(name: &str) -> String {
    let name = name.rsplit('/').next().unwrap_or_default();
    let name = name.split('.').next().unwrap_or_default();
    let clean = name.chars().filter(|c| !c.is_control());
    clean.collect::<String>().to_lowercase()
}

fn matrix(k: &Key) -> Matrix {
    let ([x, y, z, w], [a, b, c]) = (k.rotation, k.shift);
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
            a,
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
            b,
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
            c,
        ],
    ]
}

/// Prima `b`, poi `a`.
pub fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            let sum: f32 = (0..3).map(|i| a[r][i] * b[i][c]).sum();
            sum + if c == 3 { a[r][3] } else { 0.0 }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Due ossa, due fotogrammi: il figlio ruota di 90° attorno a z, il genitore si sposta.
    fn library() -> Vec<u8> {
        let mut b = vec![0u8; 104];
        let put =
            |b: &mut Vec<u8>, at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        for (name, parent) in [("radice", u32::MAX), ("figlio", 0)] {
            let mut bone = [0u8; 36];
            bone[..6].copy_from_slice(name.as_bytes());
            bone[32..].copy_from_slice(&parent.to_le_bytes());
            b.extend(bone);
        }
        let index = b.len();
        let mut head = vec![0u8; HEADER];
        head[8..13].copy_from_slice(b"PROVA");
        for (at, v) in [
            (72, 3),
            (76, 8),
            (80, 16),
            (92, 1),
            (96, 2),
            (100, 2),
            (104, 2f32.to_bits()),
        ] {
            put(&mut head, at, v);
        }
        b.extend(&head);
        b.extend((index as u32 + 148).to_le_bytes());
        b.extend(&head);
        b.extend([0; 72 + 8]); // un evento e il suo testo
        b.extend(4u32.to_le_bytes()); // blocco facoltativo
        b.extend([0; 12 + 4 + 16]); // riempimento, blocco, tabella
        b.extend([1, 0, 0, 0, 1, 0, 0, 0]);
        b.extend((1u128 << 1).to_le_bytes());
        b.extend(1u128.to_le_bytes());
        b.extend([4f32, 4.0, 4.0].iter().flat_map(|v| v.to_le_bytes()));
        b.extend([0; 12]);
        for _ in 0..2 {
            b.extend([0f32, 0.0, 0.0, 1.0].iter().flat_map(|v| v.to_le_bytes()));
        }
        b.extend([0; 24]);
        let half = (0.5f32.sqrt() * 32767.0) as i16;
        b.extend(
            [0, 0, half, 32767, 16384, 16384]
                .iter()
                .flat_map(|v: &i16| v.to_le_bytes()),
        );
        put(&mut b, 0, MAGIC);
        put(&mut b, 72, index as u32 - 96);
        put(&mut b, 84, 1);
        put(&mut b, 96, 2);
        b
    }

    #[test]
    fn child_follows_its_parent() {
        let l = Library::parse(&library()).unwrap();
        let clip = &l.clips[0];
        assert_eq!(
            (clip.name.as_str(), clip.frames, l.bones[1].parent),
            ("prova", 2, Some(0))
        );
        assert_eq!(l.pose(clip, 0.0), [IDENTITY; 2]);
        // Oltre la fine resta sull'ultimo fotogramma: x → y, poi lo spostamento del genitore.
        let child = l.pose(clip, 9.0)[1];
        let moved = [child[0][0] + child[0][3], child[1][0] + child[1][3]];
        assert!(
            (moved[0] - 4.0).abs() < 1e-3 && (moved[1] - 1.0).abs() < 1e-3,
            "{moved:?}"
        );
        let halfway = l.pose(clip, 0.25)[0];
        assert!((halfway[0][3] - 2.0).abs() < 1e-3);
    }

    #[test]
    fn damaged_files_are_rejected() {
        let good = library();
        for cut in (0..good.len()).step_by(7) {
            assert!(Library::parse(&good[..cut]).is_err());
        }
    }
}
