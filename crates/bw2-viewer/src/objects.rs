use crate::{
    mesh::visible,
    render::{DEPTH, SAMPLES},
    scene::{Batch, Detail, Surface},
    texture,
};
use glam::{Mat4, Vec3};
use std::{collections::HashMap, ops::Range};
use wgpu::util::DeviceExt;

/// Oltre questa distanza gli alberi usano la versione leggera.
const FAR: f32 = 160.0;

struct Draw {
    placed: Vec<[f32; 6]>,
    /// Raggio della sfera che contiene il modello, a scala 1.
    radius: f32,
    /// Istanze visibili: prima le vicine, poi le lontane.
    near: u32,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    instances: wgpu::Buffer,
    count: u32,
    parts: Vec<(Range<u32>, wgpu::BindGroup, Surface, Detail)>,
}

pub struct Objects {
    solid: wgpu::RenderPipeline,
    cutout: wgpu::RenderPipeline,
    blend: wgpu::RenderPipeline,
    draws: Vec<Draw>,
}

impl Objects {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        globals: &wgpu::BindGroupLayout,
        shader: &wgpu::ShaderModule,
        batches: &[Batch],
        files: &HashMap<String, Vec<u8>>,
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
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
        let bind = |view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                ],
            })
        };
        let missing = bind(&texture::fallback(device, queue));
        let textures: HashMap<&str, wgpu::BindGroup> = files
            .iter()
            .filter_map(|(name, dds)| {
                Some((name.as_str(), bind(&texture::load(device, queue, dds)?)))
            })
            .collect();
        println!("texture: {} caricate su {}", textures.len(), files.len());

        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[globals, &layout],
            push_constant_ranges: &[],
        });
        let per_vertex = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];
        let per_instance = wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x2];
        let buffers = [
            wgpu::VertexBufferLayout {
                array_stride: 32,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &per_vertex,
            },
            wgpu::VertexBufferLayout {
                array_stride: 24,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &per_instance,
            },
        ];
        let pipeline = |fragment, blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("object_vs"),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: blend.is_none(),
                    depth_compare: wgpu::CompareFunction::Greater,
                    stencil: Default::default(),
                    // Profondità invertita: un valore positivo avvicina i cortili a chi guarda.
                    bias: wgpu::DepthBiasState {
                        constant: if blend.is_some() { 16 } else { 0 },
                        slope_scale: if blend.is_some() { 1.0 } else { 0.0 },
                        clamp: 0.0,
                    },
                }),
                multisample: wgpu::MultisampleState {
                    count: SAMPLES,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            })
        };
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        let draws = batches
            .iter()
            .filter(|b| !b.indices.is_empty() && !b.instances.is_empty())
            .map(|b| {
                let floats: Vec<[f32; 8]> = b
                    .vertices
                    .iter()
                    .map(|v| {
                        let ([x, y, z], [i, j, k], [s, t]) = (v.position, v.normal, v.uv);
                        [x, y, z, i, j, k, s, t]
                    })
                    .collect();
                // Le copie su GPU richiedono dimensioni multiple di 4 byte.
                let mut indices = b.indices.clone();
                indices.resize(indices.len().next_multiple_of(2), 0);
                Draw {
                    vertices: buffer(bytemuck::cast_slice(&floats), wgpu::BufferUsages::VERTEX),
                    indices: buffer(bytemuck::cast_slice(&indices), wgpu::BufferUsages::INDEX),
                    instances: buffer(
                        bytemuck::cast_slice(&b.instances),
                        wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    ),
                    near: 0,
                    count: 0,
                    radius: b
                        .vertices
                        .iter()
                        .map(|v| Vec3::from(v.position).length())
                        .fold(0.0, f32::max),
                    placed: b.instances.clone(),
                    parts: b
                        .parts
                        .iter()
                        .map(|p| {
                            (
                                p.indices.clone(),
                                textures.get(p.texture.as_str()).unwrap_or(&missing).clone(),
                                p.surface,
                                p.range,
                            )
                        })
                        .collect(),
                }
            })
            .collect();
        Self {
            solid: pipeline("object_fs", None),
            cutout: pipeline("cutout_fs", None),
            blend: pipeline("blend_fs", Some(wgpu::BlendState::ALPHA_BLENDING)),
            draws,
        }
    }

    /// Sceglie le istanze visibili; restituisce quante sono.
    pub fn prepare(&mut self, queue: &wgpu::Queue, eye: Vec3, matrix: &Mat4) -> usize {
        let mut total = 0;
        for d in &mut self.draws {
            let (mut near, mut far) = (Vec::new(), Vec::new());
            for i in &d.placed {
                let (centre, r) = (Vec3::new(i[0], i[1], i[2]), Vec3::splat(d.radius * i[3]));
                if visible(centre - r, centre + r, matrix) {
                    if centre.distance(eye) < FAR {
                        &mut near
                    } else {
                        &mut far
                    }
                    .push(*i);
                }
            }
            d.near = near.len() as u32;
            near.append(&mut far);
            d.count = near.len() as u32;
            total += near.len();
            if !near.is_empty() {
                queue.write_buffer(&d.instances, 0, bytemuck::cast_slice(&near));
            }
        }
        total
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.draw_parts(pass, false);
        self.draw_parts(pass, true);
    }

    fn draw_parts(&self, pass: &mut wgpu::RenderPass<'_>, blended: bool) {
        for d in self.draws.iter().filter(|d| d.count > 0) {
            pass.set_vertex_buffer(0, d.vertices.slice(..));
            pass.set_vertex_buffer(1, d.instances.slice(..));
            pass.set_index_buffer(d.indices.slice(..), wgpu::IndexFormat::Uint16);
            for (triangles, texture, surface, detail) in &d.parts {
                if (*surface == Surface::Blend) != blended {
                    continue;
                }
                let instances = match detail {
                    Detail::Always => 0..d.count,
                    Detail::Near => 0..d.near,
                    Detail::Far => d.near..d.count,
                };
                if instances.is_empty() {
                    continue;
                }
                pass.set_pipeline(match surface {
                    Surface::Solid => &self.solid,
                    Surface::Cutout => &self.cutout,
                    Surface::Blend => &self.blend,
                });
                pass.set_bind_group(1, texture, &[]);
                pass.draw_indexed(triangles.clone(), 0, instances);
            }
        }
    }
}
