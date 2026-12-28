use crate::{mesh::Mesh, Result};
use bw2_formats::{
    archive::{Archive, Entry},
    map::Map,
    model::{Model, Vertex},
    terrain::Terrain,
};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    fs::File,
    ops::Range,
    path::Path,
    time::Instant,
};

pub struct Part {
    pub indices: Range<u32>,
    pub texture: String,
    /// Foglie e simili: i pixel trasparenti vengono scartati.
    pub cutout: bool,
    pub range: Detail,
}

/// A quale distanza va disegnata una parte.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    Always,
    Near,
    Far,
}

pub struct Batch {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u16>,
    pub parts: Vec<Part>,
    pub instances: Vec<[f32; 6]>,
}

pub struct Scene {
    pub terrain: Mesh,
    pub batches: Vec<Batch>,
    /// File DDS per nome.
    pub textures: HashMap<String, Vec<u8>>,
    pub camera: Option<[f32; 6]>,
}

impl Scene {
    pub fn load(path: &str) -> Result<Self> {
        let start = Instant::now();
        let path = Path::new(path);
        let terrain = Terrain::parse(&fs::read(path)?)?;
        let mut scene = Self {
            terrain: Mesh::new(&terrain),
            batches: Vec::new(),
            textures: HashMap::new(),
            camera: None,
        };
        // I `.bwe` stanno accanto ai terreni, l'archivio due cartelle sopra.
        let text = fs::read(path.with_extension("bwe"));
        let archive = path
            .ancestors()
            .nth(3)
            .map(|d| d.join("Everything.stuff"))
            .map(File::open);
        match (text, archive) {
            (Ok(text), Some(Ok(file))) => {
                let map = Map::parse(&text.iter().map(|&b| b as char).collect::<String>());
                scene.camera = map.camera;
                scene.add_objects(&map, &terrain, Archive::open(file)?)?;
            }
            _ => eprintln!("oggetti non caricati: manca il file .bwe o Everything.stuff"),
        }
        println!("caricato in {:.0?}", start.elapsed());
        Ok(scene)
    }

    fn add_objects(
        &mut self,
        map: &Map,
        terrain: &Terrain,
        mut archive: Archive<File>,
    ) -> Result<()> {
        let index: HashMap<String, Entry> = archive
            .entries
            .iter()
            .map(|e| {
                (
                    e.name
                        .rsplit('\\')
                        .next()
                        .unwrap_or_default()
                        .to_lowercase(),
                    e.clone(),
                )
            })
            .collect();
        let mut groups: BTreeMap<&str, Vec<[f32; 6]>> = BTreeMap::new();
        for o in &map.objects {
            let (sin, cos) = o.rotation.sin_cos();
            groups.entry(&o.model).or_default().push([
                o.x,
                terrain.elevation_at(o.x, o.z),
                o.z,
                o.scale,
                cos,
                sin,
            ]);
        }
        let (mut placed, mut missing) = (0, Vec::new());
        for (name, instances) in groups {
            let Some(entry) = index.get(&format!("{name}.bwm")) else {
                missing.push(name);
                continue;
            };
            let model = Model::parse(&archive.read(entry)?).map_err(|e| format!("{name}: {e}"))?;
            let mut parts = Vec::new();
            // Alberi: mesh dettagliata, mesh leggera, poi la sagoma per l'ombra.
            let is_tree = |i: usize| {
                model.meshes.get(i).is_some_and(|m| {
                    m.parts.iter().any(|p| {
                        model.materials[p.material]
                            .kind
                            .eq_ignore_ascii_case("_tree_")
                    })
                })
            };
            let selected = model.meshes.iter().enumerate().filter_map(|(i, mesh)| {
                match (is_tree(0), is_tree(1), i) {
                    (false, _, _) => Some((mesh, Detail::Always)),
                    (true, false, 0) => Some((mesh, Detail::Always)),
                    (true, true, 0) => Some((mesh, Detail::Near)),
                    (true, true, 1) => Some((mesh, Detail::Far)),
                    _ => None,
                }
            });
            for (part, range) in selected.flat_map(|(m, r)| m.parts.iter().map(move |p| (p, r))) {
                let material = &model.materials[part.material];
                let texture = material.diffuse.to_lowercase();
                if let (false, Some(e)) =
                    (self.textures.contains_key(&texture), index.get(&texture))
                {
                    self.textures.insert(texture.clone(), archive.read(e)?);
                }
                let kind = material.kind.to_lowercase();
                parts.push(Part {
                    range,
                    indices: part.indices.clone(),
                    texture,
                    cutout: ["_tree_", "_plants_", "_vines_"].contains(&kind.as_str()),
                });
            }
            placed += instances.len();
            self.batches.push(Batch {
                vertices: model.vertices,
                indices: model.indices,
                parts,
                instances,
            });
        }
        println!("{placed} oggetti posati, {} edifici e massi non ancora supportati, {} modelli mancanti {missing:?}", map.unresolved, missing.len());
        Ok(())
    }
}
