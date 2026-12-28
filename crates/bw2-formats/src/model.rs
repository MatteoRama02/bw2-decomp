//! Modelli `.bwm` (versioni 5 e 6): statici (tipo 2) e con scheletro (tipo 3).

use crate::{container, fixed_name, u32_at, Error};
use std::ops::Range;

const MAGIC: u32 = 0x2B00_B1E5;

#[derive(Debug, Clone)]
pub struct Material {
    pub diffuse: String,
    /// Categoria assegnata dagli autori, per esempio `_tree_` o `_glossy_`.
    pub kind: String,
}

#[derive(Debug, Clone)]
pub struct Part {
    pub material: usize,
    pub indices: Range<u32>,
}

#[derive(Debug, Clone)]
pub struct Mesh {
    pub name: String,
    /// Campo a +128 (0, 1 o 2): significato non ancora noto.
    pub group: u32,
    pub parts: Vec<Part>,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

/// A quali ossa segue un vertice, e quanto.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weights {
    pub bones: [u8; 4],
    pub weights: [f32; 4],
}

/// Un punto con un nome, come la porta di una casa: `bws_ep_door`.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub name: String,
    pub position: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct Model {
    pub materials: Vec<Material>,
    pub meshes: Vec<Mesh>,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u16>,
    pub bone_count: usize,
    /// Posizione a riposo di ogni osso: tre assi e l'origine.
    pub bones: Vec<[[f32; 3]; 4]>,
    pub points: Vec<Point>,
    /// Uno per vertice nei modelli con scheletro, altrimenti vuoto.
    pub skin: Vec<Weights>,
}

fn slice(b: &[u8], at: usize, size: usize) -> Result<&[u8], Error> {
    at.checked_add(size)
        .and_then(|end| b.get(at..end))
        .ok_or(Error::Truncated("modello"))
}

impl Model {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let blocks = container::parse(bytes)?;
        let d = blocks
            .iter()
            .find(|b| b.name == "MODEL")
            .map(|b| b.data)
            .ok_or_else(|| Error::Invalid("blocco MODEL assente".into()))?;
        let u = |at| u32_at(d, at).ok_or(Error::Truncated("modello"));
        let n = |at| u(at).map(|v| v as usize);
        let version = u(4)?;
        if u(0)? != MAGIC || !(5..=6).contains(&version) {
            return Err(Error::Invalid("versione del modello".into()));
        }
        let skinned = match u(132)? {
            2 => false,
            3 => true,
            other => {
                return Err(Error::Invalid(format!(
                    "tipo di modello {other} non supportato"
                )))
            }
        };
        let header_end = n(8)?.checked_add(12).ok_or(Error::Truncated("modello"))?;
        let (material_count, mesh_count, bone_count) = (n(80)?, n(84)?, n(88)?);
        let (vertex_count, stream_count, index_count) = (n(124)?, n(128)?, n(136)?);
        if stream_count != if skinned { 9 } else { 1 } {
            return Err(Error::Invalid(format!("{stream_count} flussi di vertici")));
        }
        let mut materials = Vec::new();
        for i in 0..material_count {
            let m = slice(d, 140 + i * 448, 448)?;
            materials.push(Material {
                diffuse: fixed_name(&m[..64]),
                kind: fixed_name(&m[384..]),
            });
        }
        let base = 140 + material_count * 448;
        let mut next_part = base + mesh_count * 220;
        let mut meshes = Vec::new();
        for i in 0..mesh_count {
            let at = base + i * 220;
            let m = slice(d, at, 220)?;
            let mut parts = Vec::new();
            for _ in 0..n(at + 136)? {
                let (material, start, count) =
                    (n(next_part)?, u(next_part + 4)?, u(next_part + 8)?);
                let end = start
                    .checked_add(count)
                    .filter(|&e| e as usize <= index_count);
                match end {
                    Some(end) if material < material_count => parts.push(Part {
                        material,
                        indices: start..end,
                    }),
                    _ => return Err(Error::Invalid("gruppo di triangoli".into())),
                }
                next_part += 32;
            }
            meshes.push(Mesh {
                name: fixed_name(&m[148..212]),
                group: u(at + 128)?,
                parts,
            });
        }
        let frame = |at: usize| -> Result<[[f32; 3]; 4], Error> {
            let b = slice(d, at, 48)?;
            Ok(std::array::from_fn(|i| {
                std::array::from_fn(|j| {
                    let v = &b[(i * 3 + j) * 4..];
                    f32::from_le_bytes([v[0], v[1], v[2], v[3]])
                })
            }))
        };
        let mut bones = Vec::new();
        for i in 0..bone_count {
            bones.push(frame(next_part + i * 48)?);
        }
        let first_point = next_part + bone_count * 48;
        let mut points = Vec::new();
        for i in 0..n(92)? {
            let at = first_point.saturating_add(i * 304);
            points.push(Point {
                name: fixed_name(slice(d, at.saturating_add(48), 256)?).to_lowercase(),
                position: frame(at)?[3],
            });
        }
        // Dichiarazione: numero di elementi, poi coppie (uso, tipo). Nella versione 5 non c'è
        // e il formato è sempre posizione, normale, coordinate della texture.
        let mut kinds = vec![(0, 2), (1, 2), (2, 1)];
        if version == 6 || skinned {
            let decl = header_end
                .checked_sub(136 * stream_count)
                .ok_or(Error::Truncated("modello"))?;
            kinds.clear();
            for i in 0..n(decl)?.min(16) {
                kinds.push((u(decl + 4 + i * 8)?, u(decl + 8 + i * 8)?));
            }
        }
        if !kinds.starts_with(&[(0, 2), (1, 2), (2, 1)]) || kinds[3..].iter().any(|&k| k != (2, 1))
        {
            return Err(Error::Invalid(format!("formato dei vertici {kinds:?}")));
        }
        let stride = 32 + (kinds.len() - 3) * 8;
        let vertex_bytes = slice(d, header_end, vertex_count.saturating_mul(stride))?;
        let vertices: Vec<Vertex> = vertex_bytes
            .chunks_exact(stride)
            .map(|v| {
                let f = |i: usize| {
                    f32::from_le_bytes([v[i * 4], v[i * 4 + 1], v[i * 4 + 2], v[i * 4 + 3]])
                };
                Vertex {
                    position: [f(0), f(1), f(2)],
                    normal: [f(3), f(4), f(5)],
                    uv: [f(6), f(7)],
                }
            })
            .collect();
        let mut at = header_end + vertex_bytes.len();
        let mut skin = Vec::new();
        if skinned {
            // Quattro flussi di indici, uno per byte, poi quattro di pesi.
            let bones = slice(d, at, vertex_count * 4)?;
            let weights = slice(d, at + bones.len(), vertex_count * 16)?;
            at += bones.len() + weights.len();
            for v in 0..vertex_count {
                let w = Weights {
                    bones: std::array::from_fn(|i| bones[i * vertex_count + v]),
                    weights: std::array::from_fn(|i| {
                        let b = &weights[(i * vertex_count + v) * 4..];
                        f32::from_le_bytes([b[0], b[1], b[2], b[3]])
                    }),
                };
                if (0..4).any(|i| w.weights[i] != 0.0 && usize::from(w.bones[i]) >= bone_count) {
                    return Err(Error::Invalid("osso inesistente".into()));
                }
                skin.push(w);
            }
        }
        let index_bytes = slice(d, at, index_count.saturating_mul(2))?;
        let mut indices: Vec<u16> = index_bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        if indices.iter().any(|&i| usize::from(i) >= vertices.len()) {
            return Err(Error::Invalid("indice oltre i vertici".into()));
        }
        if skinned {
            indices = unroll_strips(&mut meshes, &indices);
        }
        Ok(Self {
            materials,
            meshes,
            vertices,
            indices,
            bone_count,
            bones,
            points,
            skin,
        })
    }
}

/// I modelli con scheletro usano strisce, dove ogni indice aggiunge un triangolo: le trasforma in un elenco.
fn unroll_strips(meshes: &mut [Mesh], strips: &[u16]) -> Vec<u16> {
    let mut out = Vec::new();
    for part in meshes.iter_mut().flat_map(|m| &mut m.parts) {
        let start = out.len() as u32;
        let strip = &strips[part.indices.start as usize..part.indices.end as usize];
        for (i, t) in strip.windows(3).enumerate() {
            let [a, b, c] = [t[0], t[1], t[2]];
            if a != b && b != c && a != c {
                out.extend(if i % 2 == 0 { [a, b, c] } else { [b, a, c] });
            }
        }
        part.indices = start..out.len() as u32;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_keep_orientation_and_drop_flat_triangles() {
        let part = |indices| Part {
            material: 0,
            indices,
        };
        let mut meshes = [Mesh {
            name: String::new(),
            group: 0,
            parts: vec![part(0..4), part(4..9)],
        }];
        let list = unroll_strips(&mut meshes, &[0, 1, 2, 3, 4, 5, 6, 6, 7]);
        assert_eq!(list, [0, 1, 2, 2, 1, 3, 4, 5, 6]);
        assert_eq!(
            (
                meshes[0].parts[0].indices.clone(),
                meshes[0].parts[1].indices.clone()
            ),
            (0..6, 6..9)
        );
    }
}
