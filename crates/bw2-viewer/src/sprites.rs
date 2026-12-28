//! Disegno degli effetti visivi: rettangoli ordinati dal più lontano.

use crate::{
    effects::{Blend, Facing, Sprite},
    render::{DEPTH, SAMPLES},
    scene::Files,
    texture::Textures,
};
use bw2_formats::archive::Archive;
use glam::Vec3;
use std::{collections::HashMap, fs::File, ops::Range, rc::Rc};
use wgpu::util::DeviceExt;

type Instance = [f32; 18];

pub struct Sprites {
    archive: Archive<File>,
    index: Files,
    textures: HashMap<Rc<str>, Option<wgpu::BindGroup>>,
    pipeline: wgpu::RenderPipeline,
    instances: Option<wgpu::Buffer>,
    /// Tratti di istanze con la stessa texture.
    runs: Vec<(Rc<str>, Range<u32>)>,
}

/// Vettori dal centro ai lati destro e superiore del rettangolo.
fn axes(s: &Sprite, eye: Vec3, right: Vec3) -> (Vec3, Vec3) {
    let view = (s.centre - eye).normalize_or(Vec3::NEG_Z);
    let (x, y) = match s.facing {
        Facing::Screen => (right, view.cross(right)),
        Facing::Flat => (Vec3::X, Vec3::Z),
        Facing::Upright => (Vec3::Y.cross(view).normalize_or(right), Vec3::Y),
        Facing::Wall(d) => (d.normalize_or(Vec3::X), Vec3::Y),
        Facing::Along(d) => {
            let d = d.normalize_or(Vec3::Y);
            (d.cross(view).normalize_or(right), d)
        }
        Facing::Strip(d) => {
            let d = d.normalize_or(Vec3::X);
            (d, d.cross(view).normalize_or(Vec3::Y))
        }
    };
    // Chi segue una direzione non ruota.
    let angle = match s.facing {
        Facing::Screen | Facing::Flat => s.angle,
        _ => 0.0,
    };
    let (sin, cos) = angle.sin_cos();
    (
        (x * cos + y * sin) * s.half[0],
        (y * cos - x * sin) * s.half[1],
    )
}

impl Sprites {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        globals: &wgpu::BindGroupLayout,
        textures: &Textures,
        (archive, index): (Archive<File>, Files),
    ) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("sprites.wgsl"));
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[globals, &textures.layout],
            push_constant_ranges: &[],
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x3, 2 => Float32x3, 3 => Float32x4, 4 => Float32x4
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("effetti"),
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
                depth_compare: wgpu::CompareFunction::Greater,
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
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        Self {
            archive,
            index,
            textures: HashMap::new(),
            pipeline,
            instances: None,
            runs: Vec::new(),
        }
    }

    pub fn prepare(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        textures: &Textures,
        sprites: &[Sprite],
        (eye, right): (Vec3, Vec3),
    ) {
        self.runs.clear();
        self.instances = None;
        for s in sprites {
            if !self.textures.contains_key(&s.texture) {
                let entry = self.index.get(&*s.texture);
                let dds = entry.and_then(|e| self.archive.read(e).ok());
                let bind = dds.and_then(|d| textures.bind(device, queue, &d));
                if bind.is_none() {
                    eprintln!("texture di effetto assente: {}", s.texture);
                }
                self.textures.insert(s.texture.clone(), bind);
            }
        }
        let known = |s: &&Sprite| matches!(self.textures.get(&s.texture), Some(Some(_)));
        let mut order: Vec<&Sprite> = sprites.iter().filter(known).collect();
        if order.is_empty() {
            return;
        }
        let far = |s: &Sprite| s.centre.distance_squared(eye);
        order.sort_by(|a, b| far(b).total_cmp(&far(a)));
        let mut data: Vec<Instance> = Vec::with_capacity(order.len());
        for s in order {
            let at = data.len() as u32;
            match self.runs.last_mut() {
                Some((texture, run)) if *texture == s.texture => run.end = at + 1,
                _ => self.runs.push((s.texture.clone(), at..at + 1)),
            }
            let (x, y) = axes(s, eye, right);
            let blend = match s.blend {
                Blend::Over => 0.0,
                Blend::Add => 1.0,
                Blend::Darken => 2.0,
            };
            let ([u, v, w, h], [r, g, b, a], c) = (s.uv, s.colour, s.centre);
            data.push([
                c.x, c.y, c.z, blend, x.x, x.y, x.z, y.x, y.y, y.z, u, v, w, h, r, g, b, a,
            ]);
        }
        self.instances = Some(
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("effetti"),
                contents: bytemuck::cast_slice(&data),
                usage: wgpu::BufferUsages::VERTEX,
            }),
        );
    }

    /// Il gruppo 0 deve già contenere i valori comuni.
    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        let Some(instances) = &self.instances else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, instances.slice(..));
        for (texture, run) in &self.runs {
            if let Some(Some(bind)) = self.textures.get(texture) {
                pass.set_bind_group(1, bind, &[]);
                pass.draw(0..4, run.clone());
            }
        }
    }
}
