//! Personaggi animati: le ossa si calcolano qui, i vertici li sposta la GPU.

use crate::{
    mesh::visible,
    render::{DEPTH, SAMPLES},
    scene::{by_name, select_meshes, surface, Detail, Files, Surface},
    texture::Textures,
    Result,
};
use bw2_formats::{
    anim::{multiply, Library, Matrix, IDENTITY},
    archive::Archive,
    creature,
    model::{Material, Mesh, Model, Part, Vertex, Weights},
};
use bw2_world::ClipInfo;
use glam::{Mat3, Mat4, Quat, Vec3, Vec4};
use std::{collections::HashMap, fs, fs::File, ops::Range, path::Path};
use wgpu::util::DeviceExt;

/// Distanze oltre le quali si passa al livello di dettaglio successivo.
const DETAIL: [f32; 2] = [25.0, 70.0];

/// Un personaggio in un fotogramma.
#[derive(Debug, Clone)]
pub struct Figure {
    pub model: String,
    pub clip: String,
    pub time: f32,
    pub position: [f32; 3],
    pub facing: [f32; 2],
    pub scale: f32,
    /// Oggetto degli script a cui corrisponde.
    pub id: Option<u32>,
    pub person: bool,
    /// Rotazione aggiunta a quella dello sguardo.
    pub tilt: Quat,
    /// Parte che sporge dal terreno, da 0 a 1.
    pub rise: f32,
    /// Modello da tenere in mano.
    pub tool: Option<&'static str>,
    /// Indole di una creatura, da -1 a 1: cambia la pelle.
    pub virtue: f32,
    /// Oggetto degli script che lo tiene in mano: va disegnato lì.
    pub holder: Option<u32>,
    /// Animazione che sta finendo: nome, istante e quanto conta ancora, da 0 a 1.
    pub fading: Option<(String, f32, f32)>,
}

/// Appende un telo ai tre punti che un'asta ha apposta, visibile da tutt'e due i lati.
fn hang(model: &mut Model, cloth: &str) {
    let point = |name: &str| {
        let mut points = model.points.iter();
        points.find(|p| p.name == name).map(|p| p.position)
    };
    let corners = ["left", "right", "bottom"].map(|c| point(&format!("bws_ep_flag{c}")));
    let ([Some(left), Some(right), Some(bottom)], Some(mesh)) = (corners, model.meshes.first_mut())
    else {
        return;
    };
    let (vertex, index) = (model.vertices.len() as u16, model.indices.len() as u32);
    for (i, [x, y, z]) in [left, right, right, left].into_iter().enumerate() {
        let low = i >= 2;
        // Così il simbolo è dritto per chi sta davanti alla bandiera.
        let across = if i == 0 || i == 3 { 0.0 } else { 1.0 };
        model.vertices.push(Vertex {
            position: [x, if low { bottom[1] } else { y }, z],
            normal: [0.0, 0.0, -1.0],
            uv: [across, f32::from(u8::from(low))],
        });
    }
    let faces = [0, 1, 2, 0, 2, 3, 2, 1, 0, 3, 2, 0];
    model.indices.extend(faces.map(|i| vertex + i));
    mesh.parts.push(Part {
        material: model.materials.len(),
        indices: index..index + faces.len() as u32,
    });
    model.materials.push(Material {
        diffuse: format!("{cloth}.dds"),
        kind: "alpha".to_owned(),
    });
}

/// Osso `Weapon` nello scheletro delle persone, che ha 45 ossa.
const WEAPON: usize = 1;
const PERSON_BONES: usize = 45;
/// Altezza della vita di una persona.
const WAIST: f32 = 1.0;

/// Palmo con cui ogni creatura raccoglie: è l'osso da cui partono le dita.
fn palm(clip: &str) -> Option<usize> {
    match clip.split_once('/')?.0 {
        "bape" => Some(69),
        "bcow" | "btiger" | "blion" => Some(59),
        "bwolf" => Some(64),
        _ => None,
    }
}

/// Dagli assi e dall'origine di un osso alla matrice che moltiplica vettori colonna.
fn columns(frame: &[[f32; 3]; 4]) -> Matrix {
    std::array::from_fn(|row| std::array::from_fn(|column| frame[column][row]))
}

/// Aggiunge una rotazione alle righe della matrice di un osso.
fn tilted(bone: [[f32; 4]; 3], tilt: &Mat3) -> [[f32; 4]; 3] {
    let rows = bone.map(Vec4::from);
    std::array::from_fn(|i| {
        let r = tilt.row(i);
        (rows[0] * r.x + rows[1] * r.y + rows[2] * r.z).to_array()
    })
}

/// Animazioni e modelli disponibili, prima di arrivare alla GPU.
pub struct Studio {
    archive: Archive<File>,
    index: Files,
    libraries: Vec<Library>,
    clips: HashMap<String, (usize, usize)>,
}

impl Studio {
    pub fn load(data: &Path) -> Result<Self> {
        let mut archive = Archive::open(File::open(data.join("Everything.stuff"))?)?;
        let index = by_name(&archive);
        let mut paths: Vec<_> = fs::read_dir(data.join("Art/binary_anim_libs"))?
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("al")))
            .collect();
        paths.sort();
        let (mut libraries, mut clips) = (Vec::new(), HashMap::new());
        for path in paths {
            let library = Library::parse(&fs::read(&path)?)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            for (i, c) in library.clips.iter().enumerate() {
                clips.entry(c.name.clone()).or_insert((libraries.len(), i));
            }
            libraries.push(library);
        }
        let mut skeletons = Vec::new();
        for e in index.values().filter(|e| e.name.ends_with(".abn")) {
            skeletons.push(archive.read(e)?);
        }
        // La mano sta fuori dall'archivio.
        match fs::read(data.join("ctr/bhand.hbn")) {
            Ok(b) => skeletons.push(b),
            Err(e) => eprintln!("animazioni della mano non caricate: {e}"),
        }
        for b in skeletons {
            let library = creature::library(&b)?;
            for (i, c) in library.clips.iter().enumerate() {
                clips.entry(c.name.clone()).or_insert((libraries.len(), i));
            }
            libraries.push(library);
        }
        // Specie diverse chiamano le animazioni allo stesso modo: qui il nome comincia con il
        // modello, e `a_lion_n_move_walk` della tigre diventa `btiger/n_move_walk`.
        for entry in fs::read_dir(data.join("ctr")).into_iter().flatten() {
            let path = entry?.path();
            if !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("cbn"))
            {
                continue;
            }
            let library = creature::library(&fs::read(&path)?)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let model = path.file_stem().unwrap_or_default().to_string_lossy();
            for (i, c) in library.clips.iter().enumerate() {
                let name = c.name.splitn(3, '_').last().unwrap_or_default();
                clips.insert(
                    format!("{}/{name}", model.to_lowercase()),
                    (libraries.len(), i),
                );
            }
            libraries.push(library);
        }
        Ok(Self {
            archive,
            index,
            libraries,
            clips,
        })
    }

    /// Dove si trova il palmo di una creatura.
    fn palm(&self, f: &Figure) -> Option<Vec3> {
        let &(l, c) = self.clips.get(&f.clip)?;
        let (l, bone) = (&self.libraries[l], palm(&f.clip)?);
        let (m, rest) = (*l.pose(&l.clips[c], f.time).get(bone)?, l.unrest.get(bone)?);
        // L'origine dell'osso a riposo: la matrice inversa di una rotazione è la trasposta.
        let origin: [f32; 3] =
            std::array::from_fn(|i| -(0..3).map(|r| rest[r][i] * rest[r][3]).sum::<f32>());
        let at = Vec3::from(std::array::from_fn(|r| {
            (0..3).map(|i| m[r][i] * origin[i]).sum::<f32>() + m[r][3]
        }));
        let turn = crate::solids::turned(-f.facing[1], f.facing[0]);
        Some(Vec3::from(f.position) + turn * f.tilt * at * f.scale)
    }

    pub fn clip_info(&self) -> HashMap<String, ClipInfo> {
        self.clips
            .iter()
            .map(|(name, &(l, c))| {
                let clip = &self.libraries[l].clips[c];
                let (seconds, distance) = (clip.seconds(), clip.distance);
                (name.clone(), ClipInfo { seconds, distance })
            })
            .collect()
    }
}

struct Piece {
    triangles: Range<u32>,
    texture: wgpu::BindGroup,
    cutout: bool,
    /// Pelle di una creatura cattiva e di una buona.
    moods: Option<[wgpu::BindGroup; 2]>,
}

struct Skin {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Livelli di dettaglio, dal più fine; ogni parte ha la sua texture.
    levels: Vec<Vec<Piece>>,
    bones: usize,
    /// Posizione a riposo dell'osso che regge gli attrezzi.
    grip: Option<Matrix>,
    radius: f32,
    bounds: (Vec3, Vec3),
}

struct Bones {
    buffer: wgpu::Buffer,
    bind: wgpu::BindGroup,
    capacity: u64,
}

pub struct Actors {
    studio: Studio,
    skins: HashMap<String, Option<Skin>>,
    solid: wgpu::RenderPipeline,
    cutout: wgpu::RenderPipeline,
    moody: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    bones: Bones,
    instances: wgpu::Buffer,
    /// Modello e livello di dettaglio delle figure visibili, nell'ordine delle istanze.
    shown: Vec<(String, usize, f32)>,
}

fn storage(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, capacity: u64) -> Bones {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: capacity,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    });
    Bones {
        buffer,
        bind,
        capacity,
    }
}

/// Posizione, scala, rotazione, prima matrice e indole.
const STRIDE: u64 = 32;

fn instance_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: count as u64 * STRIDE,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Actors {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        globals: &wgpu::BindGroupLayout,
        shader: &wgpu::ShaderModule,
        textures: &Textures,
        studio: Studio,
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let groups = [globals, &textures.layout, &layout, &textures.layout];
        let layouts = [3, 4].map(|used| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &groups[..used],
                push_constant_ranges: &[],
            })
        });
        let per_vertex = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 5 => Uint8x4, 6 => Float32x4];
        let per_instance =
            wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x2, 7 => Uint32, 8 => Float32];
        let buffers = [
            wgpu::VertexBufferLayout {
                array_stride: 52,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &per_vertex,
            },
            wgpu::VertexBufferLayout {
                array_stride: STRIDE,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &per_instance,
            },
        ];
        let pipeline = |fragment, pl| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(pl),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("actor_vs"),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::Greater,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: SAMPLES,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                multiview: None,
                cache: None,
            })
        };
        Self {
            studio,
            skins: HashMap::new(),
            solid: pipeline("object_fs", &layouts[0]),
            cutout: pipeline("cutout_fs", &layouts[0]),
            moody: pipeline("mood_fs", &layouts[1]),
            bones: storage(device, &layout, 1 << 16),
            layout,
            instances: instance_buffer(device, 64),
            shown: Vec::new(),
        }
    }

    fn load(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        textures: &Textures,
        name: &str,
    ) -> Result<Skin> {
        let Studio { archive, index, .. } = &mut self.studio;
        // `asta+telo`: una bandiera, con l'immagine da appenderci.
        let (name, cloth) = name.split_once('+').unwrap_or((name, ""));
        let mut model = match index.get(&format!("{name}.csk")) {
            Some(e) => {
                let mut model = creature::model(&archive.read(e)?)?;
                // Il file indica il nome comune alle immagini di colore, rilievo e lucentezza.
                for m in &mut model.materials {
                    m.diffuse = m.diffuse.to_lowercase().replace(".dds", "_base_d.dds");
                    // Gli occhi hanno un foro trasparente davanti all'iride.
                    m.kind = "alpha".to_owned();
                }
                model
            }
            None => {
                let entry = index.get(&format!("{name}.bwm"));
                Model::parse(&archive.read(entry.ok_or("modello assente")?)?)?
            }
        };
        if !cloth.is_empty() {
            hang(&mut model, cloth);
        }
        // Un oggetto rigido è un modello con un osso solo.
        let rigid = model.skin.is_empty();
        let single = Weights {
            bones: [0; 4],
            weights: [1.0, 0.0, 0.0, 0.0],
        };
        let skin = model
            .skin
            .iter()
            .chain(rigid.then_some(&single).into_iter().cycle());
        let mut data = Vec::with_capacity(model.vertices.len() * 52);
        for (v, w) in model.vertices.iter().zip(skin) {
            for f in v.position.iter().chain(&v.normal).chain(&v.uv) {
                data.extend(f.to_le_bytes());
            }
            data.extend(w.bones);
            w.weights.iter().for_each(|f| data.extend(f.to_le_bytes()));
        }
        let mut levels = Vec::new();
        let meshes: Vec<Vec<&Mesh>> = if rigid {
            let selected = select_meshes(&model);
            let level = |skip| {
                let shown = selected.iter().filter(|(_, d)| *d != skip);
                shown.map(|(m, _)| *m).collect()
            };
            vec![level(Detail::Far), level(Detail::Near)]
        } else {
            model.meshes.iter().map(|m| vec![m]).collect()
        };
        for level in meshes {
            let mut parts = Vec::new();
            for p in level
                .iter()
                .flat_map(|m| &m.parts)
                .filter(|p| !p.indices.is_empty())
            {
                let material = &model.materials[p.material];
                let file = material.diffuse.to_lowercase();
                // Le versioni "_box" sono scatole per le grandi distanze.
                if file.is_empty() || file.contains("_box") {
                    continue;
                }
                let dds = match self.studio.index.get(&file) {
                    Some(e) => Some(self.studio.archive.read(e)?),
                    None => None,
                };
                let texture = textures.bind_or_missing(device, queue, dds.as_deref());
                let kind = material.kind.to_lowercase();
                let cutout = kind.contains("alpha") || matches!(surface(&kind), Surface::Cutout);
                let mut moods = Vec::new();
                for mood in ["evil", "good"] {
                    let file = file.replace("_base_d.dds", &format!("_{mood}_d.dds"));
                    // Mano e consiglieri non cambiano.
                    let entry = self.studio.index.get(&file);
                    if let Some(e) = entry.filter(|_| file.contains(mood) && name != "bhand") {
                        let dds = self.studio.archive.read(e)?;
                        moods.push(textures.bind_or_missing(device, queue, Some(&dds)));
                    }
                }
                parts.push(Piece {
                    triangles: p.indices.clone(),
                    texture,
                    cutout,
                    moods: moods.try_into().ok(),
                });
            }
            if !parts.is_empty() {
                levels.push(parts);
            }
        }
        let Some(finest) = levels.first() else {
            return Err("niente da disegnare".into());
        };
        let finest: Vec<Range<u32>> = finest.iter().map(|p| p.triangles.clone()).collect();
        let used = finest.iter().flat_map(|r| {
            let points = &model.indices[r.start as usize..r.end as usize];
            points.iter().map(|&i| &model.vertices[usize::from(i)])
        });
        let levels_bounds = used
            .map(|v| Vec3::from(v.position))
            .fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(p), h.max(p)));
        let mut indices = model.indices;
        indices.resize(indices.len().next_multiple_of(2), 0);
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        Ok(Skin {
            vertices: buffer(&data, wgpu::BufferUsages::VERTEX),
            indices: buffer(bytemuck::cast_slice(&indices), wgpu::BufferUsages::INDEX),
            levels,
            bones: model.bone_count.max(1),
            grip: model.bones.get(WEAPON).map(columns),
            bounds: levels_bounds,
            // Braccia e salti escono dalla posa di riposo: il margine è abbondante.
            radius: 1.5
                * model
                    .vertices
                    .iter()
                    .map(|v| Vec3::from(v.position).length())
                    .fold(0.0, f32::max),
        })
    }

    /// Dimensioni di un modello già disegnato almeno una volta.
    pub fn bounds(&self, model: &str) -> Option<(Vec3, Vec3)> {
        Some(self.skins.get(model)?.as_ref()?.bounds)
    }

    /// Calcola le pose e le manda alla GPU; restituisce quante figure sono visibili.
    pub fn prepare(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        textures: &Textures,
        figures: &[Figure],
        eye: Vec3,
        matrix: &Mat4,
    ) -> usize {
        self.shown.clear();
        let (mut bones, mut instances) = (Vec::<[f32; 4]>::new(), Vec::<u8>::new());
        for f in figures {
            // Chi è in mano a una creatura sta nel suo palmo, tenuto per la vita.
            let mut f = f.clone();
            let holder = |h| figures.iter().find(|g| g.id == Some(h));
            if let Some(at) = f.holder.and_then(holder).and_then(|g| self.studio.palm(g)) {
                f.position = (at - Vec3::Y * WAIST * f.scale).into();
            }
            let f = &f;
            for model in [Some(f.model.as_str()), f.tool].into_iter().flatten() {
                if !self.skins.contains_key(model) {
                    let skin = self.load(device, queue, textures, model);
                    if let Err(e) = &skin {
                        eprintln!("{model}: {e}");
                    }
                    self.skins.insert(model.to_owned(), skin.ok());
                }
            }
            let Some(Some(skin)) = self.skins.get(&f.model) else {
                continue;
            };
            let (centre, r) = (Vec3::from(f.position), Vec3::splat(skin.radius * f.scale));
            if !visible(centre - r, centre + r, matrix) {
                continue;
            }
            let base = bones.len() as u32;
            let pose = |clip: &str, time| {
                let &(l, c) = self.studio.clips.get(clip)?;
                let l = &self.studio.libraries[l];
                (l.bones.len() == skin.bones).then(|| l.pose(&l.clips[c], time))
            };
            let mut now = pose(&f.clip, f.time).unwrap_or_else(|| vec![IDENTITY; skin.bones]);
            let fading = f.fading.as_ref();
            if let Some((old, k)) = fading.and_then(|(c, t, k)| Some((pose(c, *t)?, *k))) {
                // Per un passaggio così breve basta mescolare le matrici.
                let new = now.as_flattened_mut().as_flattened_mut();
                for (a, b) in new.iter_mut().zip(old.as_flattened().as_flattened()) {
                    *a += (b - *a) * k;
                }
            }
            let pose = now;
            let tilt = Mat3::from_quat(f.tilt);
            let tool = f.tool.filter(|_| skin.bones == PERSON_BONES);
            let tool = tool.and_then(|t| {
                let held = self.skins.get(t)?.as_ref()?;
                Some((t, held.levels.len(), multiply(&pose[WEAPON], &skin.grip?)))
            });
            bones.extend(pose.into_iter().flat_map(|b| tilted(b, &tilt)));
            // I modelli guardano verso -z.
            let turn = [-f.facing[1], f.facing[0]];
            let [x, y, z] = f.position;
            // Le case crescono dal basso, i raccolti spuntano dal terreno.
            let house = f.rise < 1.0 && f.model.contains("abode");
            let sunk = if house { 0.0 } else { 1.0 - f.rise } * skin.bounds.1.y * f.scale;
            let mood = if house {
                -f.rise * skin.bounds.1.y
            } else {
                f.virtue.abs()
            };
            let place = [x, y - sunk, z, f.scale, turn[0], turn[1]];
            let distance = centre.distance(eye);
            let level = DETAIL.iter().filter(|&&d| distance > d).count();
            let mut show = |model: &str, levels: usize, base: u32| {
                place.iter().for_each(|v| instances.extend(v.to_le_bytes()));
                instances.extend(base.to_le_bytes());
                instances.extend(mood.to_le_bytes());
                let level = level.min(levels - 1);
                self.shown.push((model.to_owned(), level, f.virtue));
            };
            show(&f.model, skin.levels.len(), base);
            if let Some((model, levels, matrix)) = tool {
                let base = bones.len() as u32;
                bones.extend(tilted(matrix, &tilt));
                show(model, levels, base);
            }
        }
        if !self.shown.is_empty() {
            let size = bones.len() as u64 * 16;
            if size > self.bones.capacity {
                self.bones = storage(device, &self.layout, size.next_power_of_two());
            }
            if instances.len() as u64 > self.instances.size() {
                self.instances = instance_buffer(device, self.shown.len().next_power_of_two());
            }
            queue.write_buffer(&self.bones.buffer, 0, bytemuck::cast_slice(&bones));
            queue.write_buffer(&self.instances, 0, &instances);
        }
        self.shown.len()
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.shown.is_empty() {
            return;
        }
        pass.set_vertex_buffer(1, self.instances.slice(..));
        for (i, (model, level, virtue)) in self.shown.iter().enumerate() {
            let Some(Some(skin)) = self.skins.get(model) else {
                continue;
            };
            pass.set_vertex_buffer(0, skin.vertices.slice(..));
            pass.set_index_buffer(skin.indices.slice(..), wgpu::IndexFormat::Uint16);
            for p in &skin.levels[*level] {
                let mood = p.moods.as_ref().filter(|_| *virtue != 0.0);
                pass.set_pipeline(match (mood, p.cutout) {
                    (Some(_), _) => &self.moody,
                    (None, true) => &self.cutout,
                    (None, false) => &self.solid,
                });
                pass.set_bind_group(1, &p.texture, &[]);
                pass.set_bind_group(2, &self.bones.bind, &[]);
                if let Some(mood) = mood {
                    pass.set_bind_group(3, &mood[usize::from(*virtue > 0.0)], &[]);
                }
                pass.draw_indexed(p.triangles.clone(), 0, i as u32..i as u32 + 1);
            }
        }
    }
}
