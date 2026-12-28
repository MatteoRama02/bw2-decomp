//! Sottotitoli e obiettivi, con i caratteri originali del gioco.

use crate::render::{DEPTH, SAMPLES};
use bw2_formats::font::Font;
use wgpu::util::DeviceExt;

/// Altezza di una riga e larghezza massima, come parte dello schermo.
const LINE: f32 = 0.05;
const WIDTH: f32 = 0.8;
/// Lo stesso per l'elenco degli obiettivi, in alto a sinistra.
const LIST_LINE: f32 = 0.034;
/// Distanza dal bordo in basso.
const MARGIN: f32 = 0.012;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Subtitle,
    /// Una voce per riga, senza andare a capo.
    List,
}

/// Testo e schermo per cui un disegno è pronto.
type Ready = (String, (u32, u32, f32), wgpu::BindGroup);

pub struct Subtitles {
    font: Font,
    pipeline: wgpu::RenderPipeline,
    ready: [Option<Ready>; 2],
}

/// Rimpicciolisce facendo la media: da bianco e nero a sfumato.
pub fn shrink((w, h, pixels): (usize, usize, Vec<u8>), scale: f32) -> (u32, u32, Vec<u8>) {
    let size = |n: usize| ((n as f32 * scale).ceil() as usize).max(1);
    let (width, height) = (size(w), size(h));
    let span = |i: usize, limit: usize| {
        let start = ((i as f32 / scale) as usize).min(limit - 1);
        start..(((i + 1) as f32 / scale) as usize).clamp(start + 1, limit)
    };
    let mut out = Vec::with_capacity(width * height);
    for y in 0..height {
        let rows = span(y, h);
        for x in 0..width {
            let columns = span(x, w);
            let row = |y: usize| &pixels[y * w + columns.start..y * w + columns.end];
            let full: usize = rows
                .clone()
                .map(|y| row(y).iter().filter(|&&p| p != 0).count())
                .sum();
            out.push((full * 255 / (rows.len() * columns.len())) as u8);
        }
    }
    (width as u32, height as u32, out)
}

impl Subtitles {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, font: Font) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("subtitle.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sottotitoli"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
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
        Self {
            font,
            pipeline,
            ready: [None, None],
        }
    }

    /// Ridisegna il testo solo quando cambia.
    pub fn prepare(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        place: Place,
        text: Option<&str>,
        // Parte dello schermo già coperta in basso.
        cover: f32,
        (w, h): (u32, u32),
    ) {
        let ready = &mut self.ready[place as usize];
        let Some(text) = text else {
            *ready = None;
            return;
        };
        if matches!(&*ready, Some((t, key, _)) if t == text && *key == (w, h, cover)) {
            return;
        }
        let list = place == Place::List;
        let line = if list { LIST_LINE } else { LINE };
        let scale = h as f32 * line / self.font.height as f32;
        let lines = if list {
            text.lines().map(str::to_owned).collect()
        } else {
            self.font.wrap(text, w as f32 * WIDTH / scale)
        };
        if lines.is_empty() {
            *ready = None;
            return;
        }
        let (width, height, pixels) = shrink(self.font.draw(&lines, !list), scale);
        let descriptor = wgpu::TextureDescriptor {
            label: Some("sottotitolo"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        };
        let order = wgpu::util::TextureDataOrder::LayerMajor;
        let texture = device.create_texture_with_data(queue, &descriptor, order, &pixels);
        // Allineato ai pixel dello schermo, così le lettere restano nitide.
        let margin = (h as f32 * MARGIN).round();
        let (left, bottom) = if list {
            (margin, h as f32 - margin - height as f32)
        } else {
            let bottom = margin + (h as f32 * cover).round();
            ((w.saturating_sub(width) / 2) as f32, bottom)
        };
        let (w2, h2) = (2.0 / w as f32, 2.0 / h as f32);
        let rect = [
            left * w2 - 1.0,
            bottom * h2 - 1.0,
            width as f32 * w2,
            height as f32 * h2,
        ];
        let rect = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&rect),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let view = texture.create_view(&Default::default());
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: rect.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
            ],
        });
        *ready = Some((text.to_owned(), (w, h, cover), bind));
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        for (_, _, bind) in self.ready.iter().flatten() {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..4, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::shrink;

    #[test]
    fn shrinking_averages_and_stays_inside() {
        let square = (4, 2, vec![1, 1, 0, 1, 1, 1, 0, 0]);
        assert_eq!(shrink(square, 0.5), (2, 1, vec![255, 63]));
        for scale in [0.03, 0.3, 0.5625, 1.0, 1.7] {
            let (w, h, p) = shrink((101, 80, vec![1; 8080]), scale);
            assert_eq!(p.len(), (w * h) as usize);
            assert!(p.iter().all(|&v| v == 255));
        }
    }
}
