//! Superficie del terreno: colori e pesi dei livelli, più le texture di dettaglio.

use crate::texture;
use bw2_formats::terrain::Terrain;
use wgpu::util::{DeviceExt, TextureDataOrder};

/// Le mappe originali arrivano a 6 livelli.
pub const MAX_LAYERS: usize = 8;

pub struct Splat {
    size: (u32, u32),
    /// Per ogni livello, colore RGB e peso in alfa.
    layers: Vec<Vec<u8>>,
    projections: Vec<[[f32; 4]; 2]>,
    pub details: Vec<Option<Vec<u8>>>,
}

impl Splat {
    pub fn new(t: &Terrain) -> Self {
        let layers = &t.layers[..t.layers.len().min(MAX_LAYERS)];
        Self {
            size: (t.width as u32, t.height as u32),
            layers: layers
                .iter()
                .map(|l| {
                    l.colour
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .zip(&l.weight)
                        .flat_map(|(&[b, g, r], &w)| [r, g, b, w])
                        .collect()
                })
                .collect(),
            projections: layers.iter().map(|l| l.projection).collect(),
            details: vec![None; layers.len()],
        }
    }

    pub fn layer_count(&self) -> usize {
        self.layers.len()
    }
}

/// Aggiunge a un'immagine RGBA tutte le versioni ridotte, per evitare lo sfarfallio in lontananza.
fn with_mips(image: &[u8], (mut w, mut h): (usize, usize)) -> Vec<u8> {
    let mut out = image.to_vec();
    let mut start = 0;
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let next = out.len();
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let at = |dx: usize, dy: usize| {
                        u32::from(
                            out[start
                                + ((y * 2 + dy).min(h - 1) * w + (x * 2 + dx).min(w - 1)) * 4
                                + c],
                        )
                    };
                    let sum = at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1);
                    out.push((sum / 4) as u8);
                }
            }
        }
        (start, w, h) = (next, nw, nh);
    }
    out
}

pub struct Ground {
    pub layout: wgpu::PipelineLayout,
    pub bind: wgpu::BindGroup,
}

impl Ground {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        globals: &wgpu::BindGroupLayout,
        splat: &Splat,
    ) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let image = |view_dimension| wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension,
            multisampled: false,
        };
        let mut entries = vec![
            entry(
                0,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            entry(
                1,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            entry(2, image(wgpu::TextureViewDimension::D2Array)),
        ];
        entries.extend(
            (0..MAX_LAYERS as u32).map(|i| entry(3 + i, image(wgpu::TextureViewDimension::D2))),
        );
        let group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &entries,
        });

        let mut projections = [[[0f32; 4]; 2]; MAX_LAYERS];
        projections
            .iter_mut()
            .zip(&splat.projections)
            .for_each(|(to, from)| *to = *from);
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&projections),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let (width, height) = splat.size;
        let empty = vec![0; width as usize * height as usize * 4];
        let mut images: Vec<&[u8]> = splat.layers.iter().map(Vec::as_slice).collect();
        if images.is_empty() {
            images.push(&empty);
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: images.len() as u32,
        };
        let data: Vec<u8> = std::thread::scope(|s| {
            let jobs: Vec<_> = images
                .iter()
                .map(|i| s.spawn(|| with_mips(i, (width as usize, height as usize))))
                .collect();
            jobs.into_iter()
                .flat_map(|j| j.join().unwrap_or_default())
                .collect()
        });
        let maps = device
            .create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: None,
                    size,
                    mip_level_count: size.max_mips(wgpu::TextureDimension::D2),
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                TextureDataOrder::LayerMajor,
                &data,
            )
            .create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
        let details: Vec<wgpu::TextureView> = (0..MAX_LAYERS)
            .map(|i| {
                splat
                    .details
                    .get(i)
                    .and_then(Option::as_ref)
                    .and_then(|dds| texture::load(device, queue, dds))
                    .unwrap_or_else(|| texture::fallback(device, queue))
            })
            .collect();
        let mut resources = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&maps),
            },
        ];
        resources.extend(
            details
                .iter()
                .enumerate()
                .map(|(i, v)| wgpu::BindGroupEntry {
                    binding: 3 + i as u32,
                    resource: wgpu::BindingResource::TextureView(v),
                }),
        );
        Self {
            layout: device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[globals, &group],
                push_constant_ranges: &[],
            }),
            bind: device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &group,
                entries: &resources,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::with_mips;

    #[test]
    fn mips_reach_one_pixel_and_average() {
        let image: Vec<u8> = [0, 100, 100, 200].iter().flat_map(|&v| [v; 4]).collect();
        assert_eq!(with_mips(&image, (2, 2))[16..], [100; 4]);
        assert_eq!(with_mips(&[8; 4 * 4 * 2], (4, 2)).len(), 4 * (8 + 2 + 1));
    }
}
