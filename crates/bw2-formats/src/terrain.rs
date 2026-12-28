//! Terreni `.ter`.

use crate::{container, fixed_name, rle, u32_at, Error};

const MAX_SIDE: usize = 4096;

#[derive(Debug, Clone)]
pub struct Layer {
    pub texture: String,
    /// Peso 0..=255 per cella.
    pub weight: Vec<u8>,
    /// Tre byte per cella, in ordine BGR.
    pub colour: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Terrain {
    pub width: usize,
    pub height: usize,
    /// Distanza fra due campioni.
    pub cell_size: f32,
    /// Fattore da valore a 16 bit a quota.
    pub height_scale: f32,
    /// Quota del mare (ripetuta nel blocco `WaterHeader`).
    pub sea_level: f32,
    pub heights: Vec<u16>,
    pub layers: Vec<Layer>,
}

impl Terrain {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let blocks = container::parse(bytes)?;
        let get = |name: &str| {
            blocks
                .iter()
                .find(|b| b.name == name)
                .map(|b| b.data)
                .ok_or_else(|| Error::Invalid(format!("blocco {name} assente")))
        };
        let h = get("Header")?;
        let field = |i: usize| u32_at(h, i * 4).ok_or(Error::Truncated("Header"));
        if field(0)? != 2 {
            return Err(Error::Invalid(format!("versione terreno {}", field(0)?)));
        }
        let (width, height) = (field(1)? as usize, field(2)? as usize);
        if !(2..=MAX_SIDE).contains(&width) || !(2..=MAX_SIDE).contains(&height) {
            return Err(Error::Invalid(format!("dimensioni {width}x{height}")));
        }
        let count = width * height;
        let heights = rle::decode(get("HeightfieldC")?, 2, count)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        let mut layers = Vec::new();
        while let Ok(header) = get(&format!("SplatHeader{}", layers.len())) {
            let n = layers.len();
            layers.push(Layer {
                texture: fixed_name(header),
                weight: rle::decode(get(&format!("SplatData{n}C"))?, 1, count)?,
                colour: rle::decode(get(&format!("SplatColour{n}C"))?, 3, count)?,
            });
        }
        Ok(Self {
            width,
            height,
            cell_size: f32::from_bits(field(3)?),
            height_scale: f32::from_bits(field(4)?),
            sea_level: f32::from_bits(field(8)?),
            heights,
            layers,
        })
    }

    pub fn elevation(&self, x: usize, y: usize) -> f32 {
        f32::from(self.heights[y * self.width + x]) * self.height_scale
    }

    /// Colore RGB della cella: livelli mescolati in ordine secondo il peso.
    pub fn colour(&self, x: usize, y: usize) -> [u8; 3] {
        let i = y * self.width + x;
        let mut c = [0f32; 3];
        for l in &self.layers {
            let w = f32::from(l.weight[i]) / 255.0;
            for (k, v) in c.iter_mut().enumerate() {
                *v += (f32::from(l.colour[i * 3 + 2 - k]) - *v) * w;
            }
        }
        c.map(|v| v as u8)
    }
}
