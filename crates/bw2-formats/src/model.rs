//! Modelli statici `.bwm` (versioni 5 e 6, tipo 2). Quelli animati (tipo 3) non sono ancora supportati.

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

#[derive(Debug, Clone)]
pub struct Model {
    pub materials: Vec<Material>,
    pub meshes: Vec<Mesh>,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u16>,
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
        if u(132)? != 2 {
            return Err(Error::Invalid(format!(
                "tipo di modello {} non supportato",
                u(132)?
            )));
        }
        let header_end = n(8)?.checked_add(12).ok_or(Error::Truncated("modello"))?;
        let (material_count, mesh_count) = (n(80)?, n(84)?);
        let (vertex_count, stream_count, index_count) = (n(124)?, n(128)?, n(136)?);
        if stream_count != 1 {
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
        // Dichiarazione: numero di elementi, poi coppie (uso, tipo). Nella versione 5 non c'è
        // e il formato è sempre posizione, normale, coordinate della texture.
        let mut kinds = vec![(0, 2), (1, 2), (2, 1)];
        if version == 6 {
            let decl = header_end
                .checked_sub(136)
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
        let index_bytes = slice(
            d,
            header_end + vertex_bytes.len(),
            index_count.saturating_mul(2),
        )?;
        let indices: Vec<u16> = index_bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        if indices.iter().any(|&i| usize::from(i) >= vertices.len()) {
            return Err(Error::Invalid("indice oltre i vertici".into()));
        }
        Ok(Self {
            materials,
            meshes,
            vertices,
            indices,
        })
    }
}
