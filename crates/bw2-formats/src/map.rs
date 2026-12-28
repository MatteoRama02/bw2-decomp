//! Oggetti delle isole: file di testo `.bwe` con un comando per riga.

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
    /// Edifici e massi: il legame fra nome e modello non è ancora noto.
    pub unresolved: usize,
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

impl Map {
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
                "CREATE_BUILDING"
                | "CREATE_WALL_BUILDING"
                | "CREATE_MOBILE_STATIC"
                | "CREATE_TOWN_CENTRE" => map.unresolved += 1,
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
