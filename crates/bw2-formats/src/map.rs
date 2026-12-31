//! Oggetti delle isole: file di testo `.bwe` con un comando per riga.

use crate::{
    names,
    walls::{self, Paths, Segment, Tower},
};
use std::collections::BTreeMap;

/// Popoli, nell'ordine usato in tutte le tabelle del gioco.
pub const TRIBES: [&str; 5] = ["AZTEC", "JAPANESE", "EGYPTIAN", "GREEK", "NORSE"];

#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    /// Nome del modello, senza estensione, in minuscolo.
    pub model: String,
    pub x: f32,
    pub z: f32,
    /// Radianti.
    pub rotation: f32,
    pub scale: f32,
}

/// Numeri con cui gli script indicano questi tipi.
pub const ABODE: u32 = 2;
pub const FEATURE: u32 = 3;
pub const OBJECT: u32 = 8;
pub const ROCK: u32 = 33;
pub const ORE_ROCK: u32 = 34;
pub const TREE: u32 = 22;
pub const FIELD: u32 = 35;
pub const TOWN: u32 = 9;

#[derive(Debug, Clone, PartialEq)]
pub struct Site {
    pub kind: u32,
    /// Avanzamento dei lavori, da 0 a 1.
    pub built: f32,
    pub x: f32,
    pub z: f32,
    /// Città a cui appartiene; per una città, il suo numero.
    pub town: Option<u32>,
    /// Tipo di edificio, se si sa con che numero lo chiamano gli script.
    pub building: Option<u32>,
    pub objects: Vec<Object>,
}

/// Un abitante che c'è fin dall'inizio.
#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    /// Popolo e mestiere, come li numerano gli script.
    pub kind: u32,
    pub child: bool,
    pub at: [f32; 2],
    pub town: Option<u32>,
}

/// Numero di un edificio, dal nome che ha nelle mappe.
fn building(name: &str) -> Option<u32> {
    let kind = name.split_once("_ABODE_")?.1;
    let known = crate::balance::BUILDINGS.iter().position(|&b| b == kind);
    known.map(|i| i as u32)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Map {
    pub objects: Vec<Object>,
    /// Posizione iniziale della telecamera e punto osservato.
    pub camera: Option<[f32; 6]>,
    /// Nomi senza un modello conosciuto, con il numero di oggetti.
    pub unresolved: BTreeMap<String, usize>,
    /// Edifici, alberi e campi come li vedono gli script, cantieri compresi.
    pub sites: Vec<Site>,
    pub people: Vec<Person>,
    /// Numero della città di chi gioca.
    pub player_town: Option<u32>,
    /// Giocatore a cui appartiene ogni città, salvo quelle neutrali: 0 è chi gioca.
    pub owners: BTreeMap<u32, u32>,
    /// Popolo di ogni città, nell'ordine di [`TRIBES`].
    pub tribes: BTreeMap<u32, u32>,
    /// Minuti del giorno e della notte.
    pub day: Option<[f32; 2]>,
    /// Tracciati delle mura, e porte con la città a cui appartengono.
    pub walls: Vec<Vec<[f32; 2]>>,
    pub gates: Vec<(walls::Gate, Option<u32>)>,
    /// Edifici previsti ma non ancora costruiti, con il gruppo a cui appartengono.
    pub plans: Vec<(u32, Site)>,
    /// Città che sono solo un piccolo insediamento.
    pub settlements: Vec<u32>,
    /// Giacimenti: posto e minerale che contengono, o niente se sono senza fondo.
    pub lodes: Vec<([f32; 2], Option<f32>)>,
    /// Città di ogni gruppo di mura.
    wards: BTreeMap<u32, u32>,
    towers: BTreeMap<u32, Tower>,
    segments: Vec<Segment>,
}

/// `NOME(a, "b, c", d)` diventa (`NOME`, [a, `b, c`, d]).
fn command(line: &str) -> Option<(&str, Vec<String>)> {
    let (name, rest) = line.trim().split_once('(')?;
    let body = &rest[..rest.rfind(')')?];
    let (mut args, mut current, mut quoted) = (Vec::new(), String::new(), false);
    for c in body.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => args.push(std::mem::take(&mut current).trim().to_owned()),
            _ => current.push(c),
        }
    }
    args.push(current.trim().to_owned());
    Some((name, args))
}

fn number(args: &[String], i: usize) -> Option<f32> {
    args.get(i)?.parse().ok().filter(|v: &f32| v.is_finite())
}

/// Gli interi di rotazione e scala sono in millesimi.
fn thousandths(args: &[String], i: usize) -> Option<f32> {
    number(args, i).map(|v| v / 1000.0)
}

fn id(args: &[String], i: usize) -> Option<u32> {
    args.get(i)?.parse().ok()
}

fn object(args: &[String], at: usize, model: String, rotation: f32, scale: f32) -> Option<Object> {
    let (x, z) = args.get(at)?.split_once(',')?;
    Some(Object {
        model,
        x: x.trim().parse().ok()?,
        z: z.trim().parse().ok()?,
        rotation,
        scale,
    })
}

fn tree_model(name: &str) -> String {
    let species = name.to_lowercase().replace(" tree", "").replace(' ', "");
    format!("m_tree_{species}")
}

/// Lato del modello di grano.
const WHEAT: f32 = 7.74;

impl Map {
    fn add_lode(&mut self, a: &[String]) {
        let hole = || {
            let hole = "m_genericorehole".to_owned();
            object(a, 0, hole, thousandths(a, 2)?, thousandths(a, 3)?)
        };
        let Some(hole) = hole() else {
            return;
        };
        let endless = a.get(1).is_some_and(|n| n.contains("Infinite"));
        let ore = if endless { None } else { number(a, 4) };
        if endless || ore.is_some() {
            self.lodes.push(([hole.x, hole.z], ore));
            self.objects.push(hole);
        }
    }

    fn add_tower(&mut self, a: &[String]) {
        let tower = || {
            let place = object(a, 2, String::new(), thousandths(a, 4)?, 1.0)?;
            let (civilisation, kind) = a.get(3)?.split_once("_ABODE_")?;
            Some(Tower {
                x: place.x,
                z: place.z,
                civilisation: civilisation.to_lowercase(),
                rotation: place.rotation,
                group: id(a, 0)?,
                partner: if kind == "GATEHOUSE" {
                    Some(id(a, 5)?)
                } else {
                    None
                },
            })
        };
        if let (Some(id), Some(tower)) = (id(a, 1), tower()) {
            self.towers.insert(id, tower);
        }
    }

    /// Un campo è un quadrato: il quinto argomento è il lato.
    fn add_field(&mut self, a: &[String]) {
        let Some(side) = number(a, 4).filter(|s| (1.0..200.0).contains(s)) else {
            return;
        };
        let Some(centre) = object(a, 1, "m_crop_wheat_n".into(), 0.0, 1.0) else {
            return;
        };
        let count = (side / WHEAT).ceil();
        let step = side / count;
        let first = self.objects.len();
        for i in 0..(count * count) as usize {
            let (row, column) = ((i / count as usize) as f32, (i % count as usize) as f32);
            self.objects.push(Object {
                x: centre.x + (column + 0.5) * step - side / 2.0,
                z: centre.z + (row + 0.5) * step - side / 2.0,
                scale: step / WHEAT,
                ..centre.clone()
            });
        }
        self.sites.push(Site {
            kind: FIELD,
            built: 1.0,
            x: centre.x,
            z: centre.z,
            town: id(a, 0),
            building: None,
            objects: self.objects[first..].to_vec(),
        });
    }

    /// Aggiunge torri, porte e mura; i tracciati stanno nel file `.wal`.
    pub fn build_walls(&mut self, paths: &Paths) {
        self.walls = walls::lines(&self.towers, &self.segments, paths);
        for gate in walls::gates(&self.towers) {
            let town = self.wards.get(&gate.group).copied();
            let [a, b] = gate.ends;
            self.sites.push(Site {
                kind: ABODE,
                built: 1.0,
                x: (a[0] + b[0]) / 2.0,
                z: (a[1] + b[1]) / 2.0,
                town,
                building: building("GREEK_ABODE_GATEHOUSE"),
                objects: Vec::new(),
            });
            self.gates.push((gate, town));
        }
        self.objects.extend(walls::towers(&self.towers));
        self.objects
            .extend(walls::pieces(&self.towers, &self.segments, paths));
    }

    fn add_named(
        &mut self,
        args: &[String],
        at: usize,
        name: usize,
        rotation: Option<f32>,
        scale: Option<f32>,
    ) {
        let (Some(name), Some(rotation), Some(scale)) = (args.get(name), rotation, scale) else {
            return;
        };
        match names::models(name) {
            Some(models) => self.objects.extend(
                models
                    .into_iter()
                    .filter_map(|m| object(args, at, m, rotation, scale)),
            ),
            None => *self.unresolved.entry(name.clone()).or_default() += 1,
        }
    }

    /// Registra per gli script gli oggetti aggiunti da `first` in poi.
    fn add_site(&mut self, kind: u32, built: f32, first: usize) {
        let objects = self.objects[first..].to_vec();
        if let Some(&Object { x, z, .. }) = objects.first() {
            self.sites.push(Site {
                kind,
                built,
                x,
                z,
                town: None,
                building: None,
                objects,
            });
        }
    }

    fn add_building(&mut self, args: &[String], built: f32, first: usize) {
        let known = self.sites.len();
        self.add_site(ABODE, built, first);
        for site in &mut self.sites[known..] {
            site.town = id(args, 0);
            site.building = args.get(2).and_then(|name| building(name));
        }
    }

    /// Un edificio che gli script potranno far costruire. Fuori dai gruppi vale il gruppo 0.
    fn add_plan(&mut self, args: &[String]) {
        let site = (|| {
            let name = args.get(2)?;
            let (rotation, scale) = (thousandths(args, 3)?, thousandths(args, 4)?);
            let models = names::models(name)?.into_iter();
            let objects: Vec<_> = models
                .filter_map(|m| object(args, 1, m, rotation, scale))
                .collect();
            let &Object { x, z, .. } = objects.first()?;
            Some(Site {
                kind: ABODE,
                built: 0.0,
                x,
                z,
                town: id(args, 0),
                building: Some(building(name)?),
                objects,
            })
        })();
        let group = id(args, 9).unwrap_or(0);
        self.plans.extend(site.map(|s| (group, s)));
    }

    fn add_town(&mut self, args: &[String]) {
        if args.get(2).is_some_and(|owner| owner == "PLAYER_ONE") {
            self.player_town = id(args, 0);
        }
        const PLAYERS: [&str; 2] = ["PLAYER_ONE", "PLAYER_TWO"];
        let owner = args
            .get(2)
            .and_then(|o| PLAYERS.iter().position(|p| p == o));
        if let (Some(town), Some(owner)) = (id(args, 0), owner) {
            self.owners.insert(town, owner as u32);
        }
        let tribe = args.get(3).and_then(|t| TRIBES.iter().position(|n| n == t));
        if let (Some(town), Some(tribe)) = (id(args, 0), tribe) {
            self.tribes.insert(town, tribe as u32);
        }
        if let Some(Object { x, z, .. }) = object(args, 1, String::new(), 0.0, 1.0) {
            self.sites.push(Site {
                kind: TOWN,
                built: 1.0,
                x,
                z,
                town: id(args, 0),
                building: None,
                objects: Vec::new(),
            });
        }
    }

    /// Gli abitanti seguono la città a cui appartengono.
    fn add_person(&mut self, args: &[String]) {
        // Nella tabella `VillagerAge` si diventa adulti a 18 anni.
        const ADULT: f32 = 18.0;
        let person = (|| {
            let place = object(args, 0, String::new(), 0.0, 1.0)?;
            let (tribe, job) = args.get(2)?.split_once('_')?;
            let tribe = TRIBES.iter().position(|t| *t == tribe)? as u32;
            // Il primo mestiere è la casalinga; gli altri sono uomini, e qui sono tutti uguali.
            let job = u32::from(job != "HOUSEWIFE");
            let town = self.sites.iter().rfind(|s| s.kind == TOWN);
            Some(Person {
                kind: tribe * 7 + job,
                child: number(args, 3).is_some_and(|age| age < ADULT),
                at: [place.x, place.z],
                town: town.and_then(|t| t.town),
            })
        })();
        self.people.extend(person);
    }

    pub fn parse(text: &str) -> Self {
        let mut map = Self::default();
        for (name, a) in text.lines().filter_map(command) {
            let first = map.objects.len();
            match name {
                "CREATE_TREE" => map.objects.extend((|| {
                    object(&a, 1, tree_model(a.get(2)?), number(&a, 4)?, number(&a, 5)?)
                })()),
                // Qui rotazione e scala sono interi in millesimi.
                "CREATE_NAMED_FEATURE" => map.objects.extend((|| {
                    object(
                        &a,
                        0,
                        a.get(1)?.to_lowercase(),
                        number(&a, 2)? / 1000.0,
                        number(&a, 3)? / 1000.0,
                    )
                })()),
                // Il nono argomento è l'avanzamento dei lavori: i cantieri non si disegnano.
                "CREATE_BUILDING" if number(&a, 8).is_some_and(|built| built < 1.0) => {
                    map.add_named(&a, 1, 2, thousandths(&a, 3), thousandths(&a, 4));
                    map.add_building(&a, number(&a, 8).unwrap_or(0.0), first);
                    map.objects.truncate(first);
                }
                "CREATE_BUILDING"
                | "CREATE_TOWN_CENTRE"
                | "CREATE_EMBELLISHMENT"
                | "CREATE_EPIC_WONDER" => {
                    map.add_named(&a, 1, 2, thousandths(&a, 3), thousandths(&a, 4));
                }
                "CREATE_WALL_CONTAINER" => {
                    if let (Some(town), Some(group)) = (id(&a, 0), id(&a, 1)) {
                        map.wards.insert(group, town);
                    }
                }
                "CREATE_WALL_BUILDING" => map.add_tower(&a),
                "CREATE_WALL_SEGMENT" if number(&a, 3).is_none_or(|built| built >= 1.0) => {
                    if let (Some(group), Some(from), Some(to)) = (id(&a, 0), id(&a, 1), id(&a, 2)) {
                        map.segments.push(Segment { group, from, to });
                    }
                }
                "CREATE_ORE_LODE" => map.add_lode(&a),
                "CREATE_FIELD" => map.add_field(&a),
                "CREATE_PLANNED_BUILDING" | "CREATE_PLANNED_BUILDING_IN_GROUP" => map.add_plan(&a),
                "SET_DAY_LENGTH" => {
                    let minutes = |i: usize| a.get(i)?.parse().ok().filter(|m| *m > 0.0);
                    map.day = minutes(0).zip(minutes(1)).map(|(a, b)| [a, b]);
                }
                "CREATE_TOWN" => map.add_town(&a),
                "CREATE_VILLAGER_POS" => map.add_person(&a),
                "CREATE_MOBILE_STATIC" => map.add_named(&a, 0, 1, number(&a, 4), number(&a, 6)),
                "START_CAMERA_POS" => {
                    let v: Vec<f32> = (0..6).filter_map(|i| number(&a, i)).collect();
                    map.camera = v.try_into().ok();
                }
                _ => {}
            }
            match name {
                "CREATE_TREE" => map.add_site(TREE, 1.0, first),
                "CREATE_BUILDING" | "CREATE_TOWN_CENTRE" => {
                    map.add_building(&a, 1.0, first);
                    let small = a.get(2).is_some_and(|n| n.starts_with("MINOR_SETTLEMENT"));
                    map.settlements.extend(id(&a, 0).filter(|_| small));
                }
                "CREATE_NAMED_FEATURE" => map.add_site(FEATURE, 1.0, first),
                "CREATE_MOBILE_STATIC" => {
                    // Il monolito dell'isola 3 è la roccia a cui si lega la creatura.
                    const ROCKS: [&str; 4] =
                        ["m_rock", "m_boulder", "m_moai", "m_generic_monolith"];
                    let object = map.objects.get(first);
                    let model = object.map_or("", |o| o.model.as_str());
                    let kind = if model.starts_with("m_orerock") {
                        ORE_ROCK
                    } else if ROCKS.iter().any(|r| model.starts_with(r)) {
                        ROCK
                    } else {
                        OBJECT
                    };
                    map.add_site(kind, 1.0, first);
                }
                _ => {}
            }
        }
        map
    }
}
