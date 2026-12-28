//! Personaggi con scheletro proprio: i due consiglieri (`.csk` la forma, `.abn` i movimenti).
//!
//! La forma è divisa in strisce di triangoli. Ogni gruppo di strisce usa al massimo 27 ossa,
//! elencate prima del gruppo; i vertici le indicano con la posizione nell'elenco per tre.

use crate::{
    anim::{Bone, Clip, Library, Matrix, STILL},
    fixed_name,
    model::{Material, Mesh, Model, Part, Vertex, Weights},
    u32_at, Error,
};

/// Lunghezza della parte iniziale, con la firma `LiOnHeAd`.
const START: usize = 40;
const NAMES: usize = 512;
/// Nove valori per la rotazione e tre per lo spostamento.
const FRAME: usize = 48;

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8], at: usize) -> Result<Self, Error> {
        if !bytes.starts_with(b"LiOnHeAd") {
            return Err(Error::Invalid("personaggio".into()));
        }
        Ok(Self { bytes, at })
    }

    fn take(&mut self, size: usize) -> Result<&'a [u8], Error> {
        let end = self.at.checked_add(size);
        let part = end.and_then(|e| self.bytes.get(self.at..e));
        self.at = end.unwrap_or(usize::MAX);
        part.ok_or(Error::Truncated("personaggio"))
    }

    fn u(&mut self) -> Result<usize, Error> {
        Ok(u32_at(self.take(4)?, 0).unwrap_or(0) as usize)
    }

    /// Un elenco di elementi tutti della stessa misura.
    fn items(&mut self, count: usize, size: usize) -> Result<std::slice::Chunks<'a, u8>, Error> {
        Ok(self.take(count.saturating_mul(size))?.chunks(size))
    }
}

fn float(b: &[u8], i: usize) -> f32 {
    u32_at(b, i * 4).map_or(0.0, f32::from_bits)
}

fn floats<const N: usize>(b: &[u8], from: usize) -> [f32; N] {
    std::array::from_fn(|i| float(b, from + i))
}

fn short(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i * 2], b[i * 2 + 1]])
}

/// Legge la prima delle versioni contenute in un file `.csk`, fatte per schede diverse.
pub fn model(bytes: &[u8]) -> Result<Model, Error> {
    let mut r = Reader::new(bytes, START)?;
    // Versione, impronta, numero di versioni, ossa, nome della scheda, misura.
    r.take(12)?;
    let bone_count = r.u()?;
    r.take(36)?;
    let (mut materials, mut groups) = (Vec::new(), Vec::new());
    for _ in 0..r.u()? {
        r.u()?;
        let names = r.take(NAMES)?;
        materials.push(Material {
            diffuse: fixed_name(&names[128..256]),
            kind: String::new(),
        });
        for _ in 0..r.u()? {
            let bones = r.u()?;
            let bones: Vec<usize> = r
                .items(bones, 4)?
                .map(|b| u32_at(b, 0).unwrap_or(0) as usize)
                .collect();
            if bones.iter().any(|&b| b >= bone_count.min(256)) {
                return Err(Error::Invalid("ossa del personaggio".into()));
            }
            groups.push((materials.len() - 1, bones, r.u()?, r.u()?));
        }
    }
    let count = r.u()?;
    let strip: Vec<u16> = r.items(count, 2)?.map(|b| short(b, 0)).collect();
    let mut stream = |least: usize| -> Result<_, Error> {
        let (size, total) = (r.u()?, r.u()?);
        if size < least {
            return Err(Error::Invalid("vertici del personaggio".into()));
        }
        let out = r.items(total / size, size)?;
        // Fra un elenco e l'altro c'è un nome.
        r.take(32).map(|_| out)
    };
    let (skin, shape) = (stream(28)?, stream(24)?);
    let mut vertices = Vec::new();
    let mut weights = Vec::new();
    for (s, p) in skin.zip(shape) {
        let [u, v] = floats(s, 0);
        vertices.push(Vertex {
            position: floats(p, 0),
            normal: floats(p, 3),
            // L'immagine contiene mezza figura: l'altra metà la ripete a specchio.
            uv: [1.0 - (1.0 - 2.0 * u).abs(), v],
        });
        let [a, b, c] = floats(s, 4);
        weights.push((
            [4, 5, 6].map(|i| usize::from(short(s, i)) / 3),
            [a, b, c, 0.0],
        ));
    }
    let mut out = vec![
        Weights {
            bones: [0; 4],
            weights: [1.0, 0.0, 0.0, 0.0],
        };
        vertices.len()
    ];
    let (mut indices, mut parts) = (Vec::new(), Vec::new());
    for (material, bones, start, length) in groups {
        let strip = start
            .checked_add(length)
            .and_then(|end| strip.get(start..end));
        let strip = strip.ok_or(Error::Truncated("personaggio"))?;
        for &i in strip {
            let (Some((at, w)), Some(o)) =
                (weights.get(usize::from(i)), out.get_mut(usize::from(i)))
            else {
                return Err(Error::Invalid("vertici del personaggio".into()));
            };
            let bone = |k: usize| bones.get(at[k]).map_or(0, |&b| b as u8);
            *o = Weights {
                bones: [bone(0), bone(1), bone(2), 0],
                weights: *w,
            };
        }
        let first = indices.len() as u32;
        for (k, t) in strip.windows(3).enumerate() {
            if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
                // In una striscia un triangolo su due gira al contrario.
                let (b, c) = if k % 2 == 0 { (2, 1) } else { (1, 2) };
                indices.extend([t[0], t[b], t[c]]);
            }
        }
        parts.push(Part {
            material,
            indices: first..indices.len() as u32,
        });
    }
    Ok(Model {
        materials,
        meshes: vec![Mesh {
            name: String::new(),
            group: 0,
            parts,
        }],
        vertices,
        indices,
        bone_count,
        bones: Vec::new(),
        points: Vec::new(),
        skin: out,
    })
}

/// Legge un file `.abn` o `.hbn`: lo scheletro a riposo e tutti i movimenti.
pub fn library(bytes: &[u8]) -> Result<Library, Error> {
    // Nella mano (`.hbn`) ci sono due numeri in più.
    let extra = if bytes.get(8..12) == Some(b"Hand") {
        8
    } else {
        0
    };
    let mut r = Reader::new(bytes, START + 8 + extra)?;
    let count = r.u()?;
    r.u()?;
    // L'ordine delle ossa, poi padri, primi figli e fratelli.
    r.take(count.saturating_mul(4))?;
    let parents = r.items(count, 4)?;
    let bones = parents
        .enumerate()
        .map(|(i, b)| Bone {
            name: String::new(),
            parent: u32_at(b, 0)
                .map(|p| p as usize)
                .filter(|&p| p < count && p != i),
        })
        .collect();
    r.take(count.saturating_mul(8))?;
    r.u()?;
    // Posa a riposo rispetto al padre, rispetto al modello, e l'inversa della seconda.
    r.take(count.saturating_mul(2 * FRAME))?;
    let unrest: Vec<Matrix> = r
        .items(count, FRAME)?
        .map(|b| std::array::from_fn(|i| std::array::from_fn(|k| float(b, k * 3 + i))))
        .collect();
    let mut clips = Vec::new();
    let head = [0xEC, 0x0F, 0, 0, 9, 0, 0, 0];
    while let Some(next) = bytes[r.at..].windows(8).position(|w| w == head) {
        let start = r.at + next;
        let mut clip = Clip::read(bytes, start, count)?;
        // Qui nessuna animazione è segnata come ciclo: lo è se finisce com'era cominciata.
        clip.cyclic = clip.returns();
        clips.push(clip);
        r.at = start + head.len();
    }
    let mut library = Library {
        bones,
        clips,
        unrest,
        upright: STILL,
    };
    // Ogni personaggio è animato con assi suoi, per di più riflessi. All'inizio di un movimento
    // la figura è quasi dritta: gli assi giusti sono quelli più vicini alla posa a riposo.
    let start = library.clips.first().map(|c| library.pose(c, 0.0));
    if let Some(root) = start.as_ref().and_then(|p| p.first()) {
        library.upright = nearest_axes(root);
    }
    Ok(library)
}

/// Lo scambio di assi più vicino all'inversa di una rotazione.
fn nearest_axes(m: &Matrix) -> Matrix {
    let mut out = [[0.0; 4]; 3];
    let (mut rows, mut columns) = ([false; 3], [false; 3]);
    for _ in 0..3 {
        let free = (0..9).map(|i| (i / 3, i % 3));
        let free = free.filter(|&(r, c)| !rows[r] && !columns[c]);
        let best = free.max_by(|a, b| m[a.0][a.1].abs().total_cmp(&m[b.0][b.1].abs()));
        if let Some((r, c)) = best {
            (rows[r], columns[c]) = (true, true);
            out[c][r] = 1.0_f32.copysign(m[r][c]);
        }
    }
    out
}
