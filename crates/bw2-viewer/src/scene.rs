use crate::{actors::Studio, ground::Splat, mesh::Mesh, solids::turned, Result};
use bw2_formats::{
    archive::{Archive, Entry},
    balance,
    effect::Effects,
    font::Font,
    map::{Map, Object, Person, ABODE},
    model::{self, Model, Vertex},
    terrain::Terrain,
    walls,
};
use bw2_world::{toolbar::Artefact, Fixture};
use glam::Vec3;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    fs::File,
    ops::Range,
    path::Path,
    rc::Rc,
    time::Instant,
};

pub struct Part {
    pub indices: Range<u32>,
    pub texture: String,
    pub surface: Surface,
    pub range: Detail,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Solid,
    /// Foglie e simili: i pixel trasparenti vengono scartati.
    Cutout,
    /// Cortili: sfumati sul terreno, dopo tutto il resto.
    Blend,
}

/// A quale distanza va disegnata una parte.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    Always,
    Near,
    Far,
}

pub struct Batch {
    pub model: String,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u16>,
    pub parts: Vec<Part>,
    pub instances: Vec<[f32; 6]>,
}

/// File dell'archivio per nome, senza cartella.
pub type Files = HashMap<String, Entry>;

pub struct Scene {
    pub terrain: Mesh,
    pub splat: Splat,
    pub batches: Vec<Batch>,
    /// File DDS per nome.
    pub textures: HashMap<String, Vec<u8>>,
    pub camera: Option<[f32; 6]>,
    /// Presente solo quando c'è una scena da guardare.
    pub studio: Option<Studio>,
    /// Carattere dei sottotitoli.
    pub font: Option<Font>,
    /// Elenco delle scene dei consiglieri, com'è nel gioco.
    pub acts: String,
    /// Elenco delle animazioni delle creature.
    pub moves: String,
    /// Dimostrazioni della mano, per nome in minuscolo.
    pub demos: HashMap<String, Vec<bw2_formats::demo::Frame>>,
    /// Cieli dei miracoli.
    pub skies: HashMap<String, bw2_formats::sky::Sky>,
    /// Effetti visivi e archivio delle loro texture.
    pub effects: Option<Effects>,
    /// Edifici, alberi e campi che gli script possono cercare.
    pub fixtures: Vec<Fixture>,
    /// Edifici previsti, con il loro gruppo.
    pub plans: Vec<(u32, Fixture)>,
    pub settlements: Vec<u32>,
    pub lodes: Vec<([f32; 2], Option<f32>)>,
    pub walls: Vec<Vec<[f32; 2]>>,
    pub gates: Vec<bw2_world::walls::Gate>,
    pub player_town: Option<u32>,
    pub owners: HashMap<u32, u32>,
    pub tribes: HashMap<u32, u32>,
    pub day: Option<[f32; 2]>,
    pub soldiers: Vec<bw2_world::battle::Soldier>,
    pub catapults: Vec<bw2_world::siege::Catapult>,
    /// Pezzi di mura.
    pub blocks: Vec<bw2_world::walls::Block>,
    pub effect_files: Option<(Archive<File>, Files)>,
    /// Disegni della Barra strumenti, per nome.
    pub interface: HashMap<String, Vec<u8>>,
    /// Abitanti scritti nella mappa.
    pub people: Vec<Person>,
    /// Tutto ciò che si compra con i Tributi, e i materiali degli edifici.
    pub artefacts: Vec<Artefact>,
    pub costs: HashMap<u32, [f32; 3]>,
    pub ground: Rc<Terrain>,
}

fn file_name(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or_default().to_lowercase()
}

pub fn by_name(archive: &Archive<File>) -> Files {
    archive
        .entries
        .iter()
        .map(|e| (file_name(&e.name), e.clone()))
        .collect()
}

pub fn surface(kind: &str) -> Surface {
    match kind {
        "_tree_" | "_plants_" | "_vines_" | "_crop_wheat" | "_plants_norse" => Surface::Cutout,
        "_yard_" => Surface::Blend,
        _ => Surface::Solid,
    }
}

/// Sceglie le mesh da disegnare: niente collisioni né ombre, e se le prime due hanno la
/// stessa forma sono i livelli di dettaglio da vicino e da lontano.
pub fn select_meshes(model: &Model) -> Vec<(&model::Mesh, Detail)> {
    let is_tree = |m: &model::Mesh| {
        m.parts.iter().any(|p| {
            model.materials[p.material]
                .kind
                .eq_ignore_ascii_case("_tree_")
        })
    };
    if model.meshes.first().is_some_and(is_tree) {
        return match model.meshes.get(1) {
            Some(far) if is_tree(far) => vec![(&model.meshes[0], Detail::Near), (far, Detail::Far)],
            _ => vec![(&model.meshes[0], Detail::Always)],
        };
    }
    let size = |m: &model::Mesh| m.parts.iter().map(|p| p.indices.len()).sum::<usize>();
    let bounds = |m: &model::Mesh| {
        m.parts
            .iter()
            .flat_map(|p| &model.indices[p.indices.start as usize..p.indices.end as usize])
            .map(|&i| Vec3::from(model.vertices[usize::from(i)].position))
            .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)))
    };
    let shown: Vec<_> = model
        .meshes
        .iter()
        .filter(|m| {
            m.parts
                .iter()
                .any(|p| !p.indices.is_empty() && !model.materials[p.material].diffuse.is_empty())
        })
        .collect();
    let same_shape = |a, b| {
        let ((al, ah), (bl, bh)) = (bounds(a), bounds(b));
        let tolerance = (ah - al).length() * 0.2;
        size(b) < size(a) && al.distance(bl) < tolerance && ah.distance(bh) < tolerance
    };
    match shown[..] {
        [near, far, ..] if same_shape(near, far) => vec![(near, Detail::Near), (far, Detail::Far)],
        _ => shown.into_iter().map(|m| (m, Detail::Always)).collect(),
    }
}

/// Posizione, scala, coseno e seno della rotazione.
fn instance(o: &Object, terrain: &Terrain) -> [f32; 6] {
    let (sin, cos) = o.rotation.sin_cos();
    let y = terrain.elevation_at(o.x, o.z);
    [o.x, y, o.z, o.scale, cos, sin]
}

impl Scene {
    pub fn load(path: &str) -> Result<Self> {
        let start = Instant::now();
        let path = Path::new(path);
        let terrain = Rc::new(Terrain::parse(&fs::read(path)?)?);
        let mut scene = Self {
            terrain: Mesh::new(&terrain),
            splat: Splat::new(&terrain),
            batches: Vec::new(),
            textures: HashMap::new(),
            camera: None,
            studio: None,
            font: None,
            acts: String::new(),
            moves: String::new(),
            demos: HashMap::new(),
            skies: HashMap::new(),
            effects: None,
            fixtures: Vec::new(),
            plans: Vec::new(),
            settlements: Vec::new(),
            lodes: Vec::new(),
            walls: Vec::new(),
            gates: Vec::new(),
            player_town: None,
            owners: HashMap::new(),
            tribes: HashMap::new(),
            day: None,
            soldiers: Vec::new(),
            catapults: Vec::new(),
            blocks: Vec::new(),
            effect_files: None,
            interface: HashMap::new(),
            people: Vec::new(),
            artefacts: Vec::new(),
            costs: HashMap::new(),
            ground: terrain.clone(),
        };
        // L'archivio sta due cartelle sopra i terreni, i `.bwe` accanto.
        match path
            .ancestors()
            .nth(3)
            .map(|d| File::open(d.join("Everything.stuff")))
        {
            Some(Ok(file)) => {
                let mut archive = Archive::open(file)?;
                let index = by_name(&archive);
                for (detail, layer) in scene.splat.details.iter_mut().zip(&terrain.layers) {
                    match index.get(&file_name(&layer.texture)) {
                        Some(e) => *detail = Some(archive.read(e)?),
                        None => eprintln!("texture assente: {}", layer.texture),
                    }
                }
                match fs::read(path.with_extension("bwe")) {
                    Ok(text) => {
                        let mut map =
                            Map::parse(&text.iter().map(|&b| b as char).collect::<String>());
                        // Alcune isole non hanno mura.
                        let paths = match fs::read(path.with_extension("wal")) {
                            Ok(b) => walls::parse(&b)?,
                            Err(_) => walls::Paths::new(),
                        };
                        map.build_walls(&paths);
                        scene.camera = map.camera;
                        scene.people = std::mem::take(&mut map.people);
                        scene.add_objects(&map, &terrain, archive, &index)?;
                    }
                    Err(e) => eprintln!("oggetti non caricati: {e}"),
                }
            }
            _ => eprintln!("Everything.stuff non trovato: niente texture né oggetti"),
        }
        println!("caricato in {:.0?}", start.elapsed());
        Ok(scene)
    }

    /// Prepara modelli e animazioni dei personaggi.
    pub fn with_actors(mut self, path: &str) -> Result<Self> {
        let data = Path::new(path)
            .ancestors()
            .nth(3)
            .ok_or("cartella dei dati assente")?;
        self.studio = Some(Studio::load(data)?);
        let read = |name| std::fs::read(data.join(name));
        match read("VisualEffects/VisualEffectBinary.bin") {
            Ok(b) => {
                self.effects = Some(Effects::parse(&b)?);
                let archive = Archive::open(File::open(data.join("Everything.stuff"))?)?;
                let index = by_name(&archive);
                self.effect_files = Some((archive, index));
            }
            Err(e) => eprintln!("effetti visivi non caricati: {e}"),
        }
        let mut archive = Archive::open(File::open(data.join("Everything.stuff"))?)?;
        let index = by_name(&archive);
        for (name, _) in crate::toolbar::FILES {
            if let Some(e) = index.get(name) {
                self.interface.insert(name.to_owned(), archive.read(e)?);
            }
        }
        let list =
            |name| read(name).map_or(String::new(), |b| String::from_utf8_lossy(&b).into_owned());
        let artefact = |[price, state, group]: [f32; 3]| Artefact {
            price,
            state: state as u32,
            group: group as u32,
        };
        let prices = list("Balance/GameBalanceArtefact.txt");
        self.artefacts = balance::artefacts(&prices)
            .into_iter()
            .map(artefact)
            .collect();
        // Chi gioca è sempre a capo dei Greci.
        self.costs = balance::costs(&list("Balance/GameBalanceBuilding.txt"), "GREEK");
        let soldier = |v: [f32; 7]| bw2_world::battle::Soldier {
            attack: v[0],
            defence: v[1],
            health: v[2],
            // Chi combatte in mischia ha comunque una portata, ma non la usa.
            range: if v[6] > 0.0 { v[3] } else { 0.0 },
            sight: v[4],
            next: v[5],
        };
        let table = balance::soldiers(&list("Balance/GameBalanceArmy.txt"));
        self.soldiers = table.into_iter().map(soldier).collect();
        let catapult = |[range, reload, scatter]: [f32; 3]| bw2_world::siege::Catapult {
            range,
            reload,
            scatter,
        };
        let table = balance::catapults(&list("Balance/GameBalanceArmy.txt"));
        self.catapults = table.into_iter().map(catapult).collect();
        self.acts = list("advspec1.txt");
        self.moves = list("ctrspec29.txt");
        // Senza dimostrazioni le lezioni si fanno lo stesso.
        for entry in std::fs::read_dir(data.join("HandDemo"))
            .into_iter()
            .flatten()
        {
            let path = entry?.path();
            let name = path.file_stem().map(|n| n.to_string_lossy().to_lowercase());
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("hnd"))
            {
                let name = name.unwrap_or_default();
                // `TMGThrow` ha un formato diverso, ma nessuno script la chiede.
                match bw2_formats::demo::parse(&std::fs::read(&path)?) {
                    Ok(frames) => drop(self.demos.insert(name, frames)),
                    Err(_) if name == "tmgthrow" => {}
                    Err(e) => eprintln!("{name}: {e}"),
                }
            }
        }
        for name in ["volcano", "hurricane", "siren", "earthquake"] {
            let file = format!("landscape/skysettings/{}.sky", name.to_uppercase());
            if let Ok(bytes) = std::fs::read(data.join(file)) {
                let sky = bw2_formats::sky::parse(&bytes)?;
                self.skies.insert(name.to_owned(), sky);
            }
        }
        self.font = match (read("f1.met"), read("f1.fnt")) {
            (Ok(metrics), Ok(drawings)) => Some(Font::parse(&metrics, &drawings)?),
            // Senza il carattere restano voci e testo nel terminale.
            _ => None,
        };
        Ok(self)
    }

    fn add_fixtures(
        &mut self,
        map: &Map,
        terrain: &Terrain,
        archive: &mut Archive<File>,
        index: &Files,
    ) -> Result<()> {
        let mut doors: HashMap<&str, Option<Vec3>> = HashMap::new();
        let sites = map.sites.iter().map(|s| (None, s));
        let plans = map.plans.iter().map(|(group, s)| (Some(*group), s));
        for (group, site) in sites.chain(plans) {
            let parts = site.objects.iter();
            let parts: Vec<_> = parts
                .map(|o| (o.model.clone(), instance(o, terrain)))
                .collect();
            let mut door = None;
            if let (ABODE, Some(o)) = (site.kind, site.objects.first()) {
                if !doors.contains_key(o.model.as_str()) {
                    let bytes = index.get(&format!("{}.bwm", o.model));
                    let model = bytes.map(|e| archive.read(e)).transpose()?;
                    let model = model.and_then(|b| Model::parse(&b).ok());
                    let point = model.and_then(|m| {
                        let door = m.points.into_iter().find(|p| p.name == "bws_ep_door")?;
                        Some(Vec3::from(door.position))
                    });
                    doors.insert(&o.model, point);
                }
                let [x, y, z, scale, cos, sin] = parts[0].1;
                door = doors[o.model.as_str()].map(|p| {
                    let at = Vec3::new(x, y, z) + turned(cos, sin) * p * scale;
                    [at.x, terrain.elevation_at(at.x, at.z), at.z]
                });
            }
            let fixture = Fixture {
                kind: site.kind,
                position: [site.x, terrain.elevation_at(site.x, site.z), site.z],
                built: site.built,
                town: site.town,
                building: site.building,
                door,
                parts,
            };
            match group {
                Some(group) => self.plans.push((group, fixture)),
                None => self.fixtures.push(fixture),
            }
        }
        Ok(())
    }

    fn add_objects(
        &mut self,
        map: &Map,
        terrain: &Terrain,
        mut archive: Archive<File>,
        index: &Files,
    ) -> Result<()> {
        let mut groups: BTreeMap<&str, Vec<[f32; 6]>> = BTreeMap::new();
        for o in &map.objects {
            groups
                .entry(&o.model)
                .or_default()
                .push(instance(o, terrain));
        }
        self.player_town = map.player_town;
        self.walls.clone_from(&map.walls);
        let gates = map.gates.iter().map(|(g, town)| {
            let leaves = g.leaves.iter();
            let leaves = leaves.map(|o| (o.model.clone(), instance(o, terrain)));
            bw2_world::walls::Gate::new(g.ends, *town, leaves.collect())
        });
        self.gates = gates.collect();
        let walls = groups.iter().filter(|(name, _)| name.contains("wallfull"));
        let blocks = walls.flat_map(|(name, all)| all.iter().map(|&i| (name.to_string(), i)));
        self.blocks = blocks.map(bw2_world::walls::Block::new).collect();
        self.tribes = map.tribes.iter().map(|(&a, &b)| (a, b)).collect();
        self.day = map.day;
        self.settlements.clone_from(&map.settlements);
        self.lodes.clone_from(&map.lodes);
        self.owners = map.owners.iter().map(|(&a, &b)| (a, b)).collect();
        self.add_fixtures(map, terrain, &mut archive, index)?;
        let (mut placed, mut missing) = (0, Vec::new());
        for (name, instances) in groups {
            let Some(entry) = index.get(&format!("{name}.bwm")) else {
                missing.push(name);
                continue;
            };
            let model = match Model::parse(&archive.read(entry)?) {
                Ok(model) => model,
                Err(e) => {
                    eprintln!("{name} non letto: {e}");
                    continue;
                }
            };
            let mut parts = Vec::new();
            let selected = select_meshes(&model);
            for (part, range) in selected
                .into_iter()
                .flat_map(|(m, r)| m.parts.iter().map(move |p| (p, r)))
            {
                let material = &model.materials[part.material];
                let texture = material.diffuse.to_lowercase();
                // Collisioni, e rampicanti che compaiono solo nelle città malvagie.
                if texture.is_empty() || texture.contains("_evil_") {
                    continue;
                }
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
                    surface: surface(&kind),
                });
            }
            placed += instances.len();
            self.batches.push(Batch {
                model: name.to_owned(),
                vertices: model.vertices,
                indices: model.indices,
                parts,
                instances,
            });
        }
        println!(
            "{placed} oggetti posati, {} senza modello noto, modelli assenti: {missing:?}",
            map.unresolved.values().sum::<usize>()
        );
        for (name, n) in &map.unresolved {
            println!("  sconosciuto: {name} ({n})");
        }
        Ok(())
    }
}
