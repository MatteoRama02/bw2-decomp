//! Disegno della Barra strumenti sopra la scena.

use crate::{
    render::{DEPTH, SAMPLES},
    subtitle::shrink,
    texture::Textures,
    toolbar::{Align, Bar, Look, FILES, HEIGHT},
};
use bw2_formats::font::Font;
use std::collections::{HashMap, HashSet};
use wgpu::util::DeviceExt;

/// Testo, altezza della riga e larghezza massima, in pixel.
type Key = (String, u32, u32);
type Instance = [f32; 12];

pub struct Panel {
    font: Font,
    pipeline: wgpu::RenderPipeline,
    images: HashMap<&'static str, (f32, wgpu::BindGroup)>,
    /// Testi già disegnati, con le loro misure.
    texts: HashMap<Key, ([f32; 2], wgpu::BindGroup)>,
    instances: Option<wgpu::Buffer>,
    /// Che cosa disegnare in ogni istanza.
    order: Vec<Source>,
}

enum Source {
    Image(&'static str),
    Text(Key),
}

impl Panel {
    pub fn new(
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        format: wgpu::TextureFormat,
        textures: &Textures,
        font: Font,
        files: &HashMap<String, Vec<u8>>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("panel.wgsl"));
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&textures.layout],
            push_constant_ranges: &[],
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("barra strumenti"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                }],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        let image = |(name, side): (&'static str, f32)| {
            let bind = textures.bind(device, queue, files.get(name)?)?;
            Some((name, (side, bind)))
        };
        Self {
            font,
            pipeline,
            images: FILES.into_iter().filter_map(image).collect(),
            texts: HashMap::new(),
            instances: None,
            order: Vec::new(),
        }
    }

    pub fn prepare(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        textures: &Textures,
        bar: &Bar,
        (w, h): (u32, u32),
    ) {
        self.order.clear();
        self.instances = None;
        let scale = h as f32 / HEIGHT;
        let mut data: Vec<Instance> = Vec::new();
        let place = |[x, y, w2, h2]: [f32; 4]| {
            let (sx, sy) = (2.0 / w as f32, 2.0 / h as f32);
            [x * sx - 1.0, 1.0 - y * sy, w2 * sx, -h2 * sy]
        };
        for piece in &bar.pieces {
            let mut rect = piece.rect.map(|v| v * scale);
            let (uv, source) = match &piece.look {
                Look::Image(name, from) => {
                    let Some((side, _)) = self.images.get(name) else {
                        continue;
                    };
                    (from.map(|v| v / side), Source::Image(name))
                }
                Look::Text(text, line, align, width) => {
                    let wrap = (width * scale).min(1e6) as u32;
                    let key = (text.clone(), (line * scale).round().max(1.0) as u32, wrap);
                    let Some(size) = self.write(device, queue, textures, &key) else {
                        continue;
                    };
                    if *align == Align::Centre {
                        rect[0] -= size[0] / 2.0;
                    }
                    // Sui pixel interi le lettere restano nitide.
                    rect = [rect[0].round(), rect[1].round(), size[0], size[1]];
                    ([0.0, 0.0, 1.0, 1.0], Source::Text(key))
                }
            };
            let values = [place(rect), uv, piece.tint];
            data.push(std::array::from_fn(|i| values[i / 4][i % 4]));
            self.order.push(source);
        }
        let used = self.order.iter().filter_map(|s| match s {
            Source::Text(key) => Some(key),
            Source::Image(_) => None,
        });
        let used: HashSet<&Key> = used.collect();
        self.texts.retain(|k, _| used.contains(k));
        if !data.is_empty() {
            let descriptor = wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&data),
                usage: wgpu::BufferUsages::VERTEX,
            };
            self.instances = Some(device.create_buffer_init(&descriptor));
        }
    }

    /// Disegna un testo, se non c'è già, e ne dà le misure.
    fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        textures: &Textures,
        key: &Key,
    ) -> Option<[f32; 2]> {
        if let Some((size, _)) = self.texts.get(key) {
            return Some(*size);
        }
        let (text, line, width) = key;
        let scale = *line as f32 / self.font.height as f32;
        let lines = self.font.wrap(text, *width as f32 / scale);
        if lines.is_empty() {
            return None;
        }
        let (width, height, ink) = shrink(self.font.draw(&lines, false), scale);
        let pixels: Vec<u8> = ink.iter().flat_map(|&a| [255, 255, 255, a]).collect();
        let descriptor = wgpu::TextureDescriptor {
            label: Some("scritta"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        };
        let order = wgpu::util::TextureDataOrder::LayerMajor;
        let texture = device.create_texture_with_data(queue, &descriptor, order, &pixels);
        let bind = textures.group(device, &texture.create_view(&Default::default()));
        let size = [width as f32, height as f32];
        self.texts.insert(key.clone(), (size, bind));
        Some(size)
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        let Some(instances) = &self.instances else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, instances.slice(..));
        for (i, source) in (0..).zip(&self.order) {
            let bind = match source {
                Source::Image(name) => self.images.get(name).map(|(_, b)| b),
                Source::Text(key) => self.texts.get(key).map(|(_, b)| b),
            };
            if let Some(bind) = bind {
                pass.set_bind_group(0, bind, &[]);
                pass.draw(0..4, i..i + 1);
            }
        }
    }
}
