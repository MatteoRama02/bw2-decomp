use crate::{
    actors::{Actors, Figure},
    camera::Camera,
    effects::Sprite,
    ground::Ground,
    mesh::{Chunk, Vertex},
    objects::Objects,
    panel::Panel,
    scene::Scene,
    sky::Light,
    sprites::Sprites,
    subtitle::{Place, Subtitles},
    texture::Textures,
    toolbar::{Bar, HEIGHT},
};
use glam::Vec3;
use wgpu::util::DeviceExt;

pub const SAMPLES: u32 = 4;
pub const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Ciò che una scena aggiunge all'isola: personaggi, dissolvenza e bande.
#[derive(Clone, Default)]
pub struct Extras {
    pub light: Light,
    pub fade: [f32; 4],
    pub widescreen: bool,
    pub figures: Vec<Figure>,
    pub subtitle: Option<String>,
    /// Obiettivi, uno per riga.
    pub list: Option<String>,
    pub sprites: Vec<Sprite>,
    pub bar: Bar,
}

/// Altezza di ciascuna banda, come parte di mezzo schermo.
const BAR: f32 = 0.24;

pub struct Renderer {
    terrain: wgpu::RenderPipeline,
    water: wgpu::RenderPipeline,
    seabed: wgpu::RenderPipeline,
    overlay: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
    objects: Objects,
    textures: Textures,
    actors: Option<Actors>,
    subtitles: Option<Subtitles>,
    panel: Option<Panel>,
    sprites: Option<Sprites>,
    ground: wgpu::BindGroup,
    layer_count: f32,
    globals: wgpu::Buffer,
    bind: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    chunks: Vec<Chunk>,
    size: Vec3,
    water_level: f32,
    format: wgpu::TextureFormat,
    targets: Option<(u32, u32, wgpu::TextureView, wgpu::TextureView)>,
}

impl Renderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        scene: Scene,
    ) -> Self {
        let mesh = scene.terrain;
        let source = concat!(include_str!("shader.wgsl"), include_str!("objects.wgsl"));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        let globals = buffer(
            &[0; 272],
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let ground = Ground::new(device, queue, &layout, &scene.splat);
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4];
        let vertex = wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attributes,
        };
        let pipeline = |pl: &wgpu::PipelineLayout,
                        vs: &str,
                        fs: &str,
                        buffers: &[wgpu::VertexBufferLayout],
                        topology,
                        cull_mode,
                        write| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(vs),
                layout: Some(pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    cull_mode,
                    // La proiezione specchia x, e con essa il verso dei triangoli.
                    front_face: wgpu::FrontFace::Cw,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: write,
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
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            })
        };
        let textures = Textures::new(device, queue);
        let actors = scene
            .studio
            .map(|s| Actors::new(device, format, &layout, &shader, &textures, s));
        let sprites = scene
            .effect_files
            .map(|f| Sprites::new(device, format, &layout, &textures, f));
        let objects = Objects::new(
            (device, queue),
            format,
            &layout,
            &shader,
            &scene.batches,
            &scene.textures,
            &textures,
        );
        let panel = scene.font.clone();
        let panel =
            panel.map(|f| Panel::new((device, queue), format, &textures, f, &scene.interface));
        Self {
            objects,
            textures,
            actors,
            sprites,
            panel,
            subtitles: scene.font.map(|f| Subtitles::new(device, format, f)),
            ground: ground.bind,
            layer_count: scene.splat.layer_count() as f32,
            terrain: pipeline(
                &ground.layout,
                "terrain_vs",
                "terrain_fs",
                &[vertex],
                wgpu::PrimitiveTopology::TriangleList,
                Some(wgpu::Face::Back),
                true,
            ),
            water: pipeline(
                &pl,
                "water_vs",
                "water_fs",
                &[],
                wgpu::PrimitiveTopology::TriangleStrip,
                None,
                false,
            ),
            seabed: pipeline(
                &pl,
                "water_vs",
                "seabed_fs",
                &[],
                wgpu::PrimitiveTopology::TriangleStrip,
                None,
                true,
            ),
            sky: pipeline(
                &pl,
                "overlay_vs",
                "sky_fs",
                &[],
                wgpu::PrimitiveTopology::TriangleStrip,
                None,
                false,
            ),
            overlay: pipeline(
                &pl,
                "overlay_vs",
                "overlay_fs",
                &[],
                wgpu::PrimitiveTopology::TriangleStrip,
                None,
                false,
            ),
            globals,
            bind,
            vertices: buffer(
                bytemuck::cast_slice(&mesh.vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                bytemuck::cast_slice(&mesh.indices),
                wgpu::BufferUsages::INDEX,
            ),
            chunks: mesh.chunks,
            size: mesh.size,
            water_level: mesh.water,
            format,
            targets: None,
        }
    }

    /// Disegna un fotogramma; restituisce blocchi di terreno e oggetti visibili.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        (w, h): (u32, u32),
        (camera, extras): (&Camera, &Extras),
    ) -> (usize, usize) {
        if self.targets.as_ref().is_none_or(|t| (t.0, t.1) != (w, h)) {
            let make = |format| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: None,
                        size: wgpu::Extent3d {
                            width: w,
                            height: h,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: SAMPLES,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            self.targets = Some((w, h, make(self.format), make(DEPTH)));
        }
        let Some((_, _, colour, depth)) = &self.targets else {
            return (0, 0);
        };
        let matrix = camera.matrix(w as f32 / h as f32);
        let mut data = matrix.to_cols_array().to_vec();
        data.extend(
            camera
                .eye
                .extend(if extras.widescreen { BAR } else { 0.0 })
                .to_array(),
        );
        data.extend([self.water_level, self.size.x, self.size.z, self.layer_count]);
        data.extend(extras.fade);
        let l = &extras.light;
        data.extend(matrix.inverse().to_cols_array());
        for v in [
            l.from.extend(0.0),
            l.sun.extend(l.night),
            l.colour.extend(0.0),
            l.ambient.extend(0.0),
            l.horizon.extend(0.0),
            l.zenith.extend(0.0),
        ] {
            data.extend(v.to_array());
        }
        queue.write_buffer(&self.globals, 0, bytemuck::cast_slice(&data));
        let mut objects = self.objects.prepare(queue, camera.eye, &matrix);
        if let Some(actors) = &mut self.actors {
            objects += actors.prepare(
                (device, queue),
                &self.textures,
                &extras.figures,
                camera.eye,
                &matrix,
            );
        }
        if let Some(s) = &mut self.sprites {
            let view = (camera.eye, camera.right());
            s.prepare((device, queue), &self.textures, &extras.sprites, view);
        }
        if let Some(s) = &mut self.subtitles {
            let cover = extras.bar.cover / HEIGHT;
            let texts = [
                (Place::Subtitle, &extras.subtitle),
                (Place::List, &extras.list),
            ];
            for (place, text) in texts {
                s.prepare((device, queue), place, text.as_deref(), cover, (w, h));
            }
        }
        if let Some(p) = &mut self.panel {
            p.prepare((device, queue), &self.textures, &extras.bar, (w, h));
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: colour,
                resolve_target: Some(view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_pipeline(&self.sky);
        pass.draw(0..4, 0..1);
        pass.set_pipeline(&self.terrain);
        pass.set_bind_group(1, &self.ground, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        let mut visible = 0;
        for c in self.chunks.iter().filter(|c| c.visible(&matrix)) {
            pass.draw_indexed(c.indices.clone(), 0, 0..1);
            visible += 1;
        }
        if let Some(actors) = &self.actors {
            actors.draw(&mut pass);
        }
        self.objects.draw(&mut pass);
        pass.set_pipeline(&self.seabed);
        pass.draw(0..4, 1..2);
        pass.set_pipeline(&self.water);
        pass.draw(0..4, 0..1);
        if let Some(s) = &self.sprites {
            s.draw(&mut pass);
        }
        if extras.widescreen || extras.fade[3] > 0.0 {
            pass.set_pipeline(&self.overlay);
            pass.draw(0..4, 0..1);
        }
        if let Some(p) = &self.panel {
            p.draw(&mut pass);
        }
        if let Some(s) = &self.subtitles {
            s.draw(&mut pass);
        }
        (visible, objects)
    }

    pub fn take(&mut self, model: &str, instance: &[f32; 6]) {
        self.objects.take(model, instance);
    }

    pub fn bounds(&self, model: &str) -> Option<(Vec3, Vec3)> {
        self.actors.as_ref()?.bounds(model)
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }
}
