//! Oggetti delle isole: file di testo `.bwe` con un comando per riga.

use crate::{
    names,
    walls::{self, Paths, Segment, Tower},
};
use std::collections::BTreeMap;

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

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Map {
    pub objects: Vec<Object>,
    /// Posizione iniziale della telecamera e punto osservato.
    pub camera: Option<[f32; 6]>,
    /// Nomi senza un modello conosciuto, con il numero di oggetti.
    pub unresolved: BTreeMap<String, usize>,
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
    fn add_tower(&mut self, a: &[String]) {
        let tower = || {
            let place = object(a, 2, String::new(), thousandths(a, 4)?, 1.0)?;
            let (civilisation, kind) = a.get(3)?.split_once("_ABODE_")?;
            Some(Tower {
                x: place.x,
                z: place.z,
                civilisation: civilisation.to_lowercase(),
                rotation: place.rotation,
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
        for i in 0..(count * count) as usize {
            let (row, column) = ((i / count as usize) as f32, (i % count as usize) as f32);
            self.objects.push(Object {
                x: centre.x + (column + 0.5) * step - side / 2.0,
                z: centre.z + (row + 0.5) * step - side / 2.0,
                scale: step / WHEAT,
                ..centre.clone()
            });
        }
    }

    /// Aggiunge torri, porte e mura; i tracciati stanno nel file `.wal`.
    pub fn build_walls(&mut self, paths: &Paths) {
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

    pub fn parse(text: &str) -> Self {
        let mut map = Self::default();
        for (name, a) in text.lines().filter_map(command) {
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
                "CREATE_BUILDING" if number(&a, 8).is_some_and(|built| built < 1.0) => {}
                "CREATE_BUILDING"
                | "CREATE_TOWN_CENTRE"
                | "CREATE_EMBELLISHMENT"
                | "CREATE_EPIC_WONDER" => {
                    map.add_named(&a, 1, 2, thousandths(&a, 3), thousandths(&a, 4));
                }
                "CREATE_WALL_BUILDING" => map.add_tower(&a),
                "CREATE_WALL_SEGMENT" if number(&a, 3).is_none_or(|built| built >= 1.0) => {
                    if let (Some(group), Some(from), Some(to)) = (id(&a, 0), id(&a, 1), id(&a, 2)) {
                        map.segments.push(Segment { group, from, to });
                    }
                }
                "CREATE_FIELD" => map.add_field(&a),
                "CREATE_MOBILE_STATIC" => map.add_named(&a, 0, 1, number(&a, 4), number(&a, 6)),
                "START_CAMERA_POS" => {
                    let v: Vec<f32> = (0..6).filter_map(|i| number(&a, i)).collect();
                    map.camera = v.try_into().ok();
                }
                _ => {}
            }
        }
        map
    }
}
