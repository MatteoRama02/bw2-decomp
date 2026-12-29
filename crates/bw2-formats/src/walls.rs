//! Mura delle città: tracciati `.wal`, porte e pezzi di muro.

use crate::{container, map::Object, u32_at, Error};
use std::collections::{BTreeMap, HashMap};

/// Tracciati per nome, `Wall{gruppo}_{da}_{a}`: punti (x, z).
pub type Paths = HashMap<String, Vec<[f32; 2]>>;

/// Lunghezza di un pezzo di muro, lungo il suo asse z.
const PIECE: f32 = 4.7;

pub fn parse(bytes: &[u8]) -> Result<Paths, Error> {
    let mut paths = Paths::new();
    for block in container::parse(bytes)? {
        if block.name == "WallVersion" {
            continue;
        }
        let count = u32_at(block.data, 0).ok_or(Error::Truncated("mura"))? as usize;
        let points = block.data[4..].as_chunks::<12>().0;
        if points.len() != count {
            return Err(Error::Invalid(format!("tracciato {}", block.name)));
        }
        let float =
            |p: &[u8; 12], i: usize| f32::from_le_bytes([p[i], p[i + 1], p[i + 2], p[i + 3]]);
        paths.insert(
            block.name.to_string(),
            points.iter().map(|p| [float(p, 0), float(p, 8)]).collect(),
        );
    }
    Ok(paths)
}

/// Torre, oppure una delle due metà di una porta.
#[derive(Debug, Clone, PartialEq)]
pub struct Tower {
    pub x: f32,
    pub z: f32,
    pub civilisation: String,
    pub rotation: f32,
    /// Tratto di mura a cui appartiene.
    pub group: u32,
    /// Per le porte, l'altra metà.
    pub partner: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub group: u32,
    pub from: u32,
    pub to: u32,
}

/// Lunghezza di un'anta, dai modelli.
fn leaf(civilisation: &str) -> f32 {
    match civilisation {
        "aztec" => 5.19,
        "japanese" => 5.99,
        "norse" => 4.69,
        _ => 4.8,
    }
}

/// Una porta: i due torrioni, il gruppo di mura e le ante.
#[derive(Debug, Clone, PartialEq)]
pub struct Gate {
    pub ends: [[f32; 2]; 2],
    pub group: u32,
    pub leaves: Vec<Object>,
}

/// L'anta che parte da un torrione verso l'altro.
fn leaf_of(id: u32, towers: &BTreeMap<u32, Tower>) -> Option<Object> {
    let t = towers.get(&id)?;
    let partner = t.partner?;
    let p = towers.get(&partner)?;
    let along = (p.x - t.x).hypot(p.z - t.z) / 2.0 - leaf(&t.civilisation);
    let mirrored = if id > partner { "_mirrored" } else { "" };
    let (sin, cos) = t.rotation.sin_cos();
    Some(Object {
        model: format!("m_{}gate_tech01{mirrored}", t.civilisation),
        x: t.x + cos * along,
        z: t.z + sin * along,
        rotation: t.rotation,
        scale: 1.0,
    })
}

pub fn gates(towers: &BTreeMap<u32, Tower>) -> Vec<Gate> {
    let gate = |(&id, t): (&u32, &Tower)| {
        let partner = t.partner.filter(|p| id < *p)?;
        let p = towers.get(&partner)?;
        Some(Gate {
            ends: [[t.x, t.z], [p.x, p.z]],
            group: t.group,
            leaves: [id, partner]
                .iter()
                .filter_map(|&i| leaf_of(i, towers))
                .collect(),
        })
    };
    towers.iter().filter_map(gate).collect()
}

/// I tracciati delle mura; senza tracciato si va dritti da torre a torre.
pub fn lines(
    towers: &BTreeMap<u32, Tower>,
    segments: &[Segment],
    paths: &Paths,
) -> Vec<Vec<[f32; 2]>> {
    let line = |s: &Segment| {
        let (a, b) = (towers.get(&s.from)?, towers.get(&s.to)?);
        let path = paths.get(&format!("Wall{}_{}_{}", s.group, s.from, s.to));
        Some(
            path.cloned()
                .unwrap_or_else(|| vec![[a.x, a.z], [b.x, b.z]]),
        )
    };
    segments.iter().filter_map(line).collect()
}

/// Torri e porte. Le due metà di una porta si guardano lungo l'asse x e le ante si toccano al centro.
pub fn towers(towers: &BTreeMap<u32, Tower>) -> Vec<Object> {
    let mut out = Vec::new();
    for (id, t) in towers {
        let civ = &t.civilisation;
        let mut add = |model: String, along: f32| {
            let (sin, cos) = t.rotation.sin_cos();
            out.push(Object {
                model,
                x: t.x + cos * along,
                z: t.z + sin * along,
                rotation: t.rotation,
                scale: 1.0,
            });
        };
        let Some(partner) = t.partner else {
            add(format!("m_{civ}towerbase_tech01"), 0.0);
            add(format!("m_{civ}tower_tech01"), 0.0);
            continue;
        };
        // Una metà è girata di 180 gradi: la versione specchiata le riporta la stessa facciata.
        let mirrored = if *id > partner { "_mirrored" } else { "" };
        add(format!("m_{civ}gatehouse_tech01{mirrored}"), 0.0);
        out.extend(leaf_of(*id, towers));
    }
    out
}

/// Pezzi di muro a distanza regolare lungo i tracciati; senza tracciato si va dritti da torre a torre.
pub fn pieces(towers: &BTreeMap<u32, Tower>, segments: &[Segment], paths: &Paths) -> Vec<Object> {
    let mut out = Vec::new();
    for s in segments {
        let (Some(a), Some(b)) = (towers.get(&s.from), towers.get(&s.to)) else {
            continue;
        };
        let straight = vec![[a.x, a.z], [b.x, b.z]];
        let path = paths
            .get(&format!("Wall{}_{}_{}", s.group, s.from, s.to))
            .unwrap_or(&straight);
        let lengths: Vec<f32> = path
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .collect();
        let total: f32 = lengths.iter().sum();
        // Un tracciato assurdo non deve generare milioni di pezzi.
        if !(0.1..20_000.0).contains(&total) {
            continue;
        }
        let count = (total / PIECE).ceil();
        let (mut edge, mut before) = (0, 0.0);
        for i in 0..count as usize {
            let at = (i as f32 + 0.5) * total / count;
            while edge + 1 < lengths.len() && before + lengths[edge] < at {
                before += lengths[edge];
                edge += 1;
            }
            let ([x0, z0], [x1, z1]) = (path[edge], path[edge + 1]);
            let (dx, dz) = (x1 - x0, z1 - z0);
            let t = (at - before) / lengths[edge].max(f32::EPSILON);
            out.push(Object {
                model: format!("m_{}wallfull_tech01", a.civilisation),
                x: x0 + dx * t,
                z: z0 + dz * t,
                rotation: (-dx).atan2(dz),
                scale: 1.0,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tower(x: f32, rotation: f32, partner: Option<u32>) -> Tower {
        Tower {
            x,
            z: 0.0,
            civilisation: "greek".into(),
            rotation,
            group: 0,
            partner,
        }
    }

    #[test]
    fn pieces_follow_the_path() {
        let t = BTreeMap::from([(0, tower(0.0, 0.0, None)), (1, tower(9.4, 0.0, None))]);
        let s = [Segment {
            group: 3,
            from: 0,
            to: 1,
        }];
        let straight = pieces(&t, &s, &Paths::new());
        assert_eq!(straight.len(), 2);
        assert!((straight[0].x - 2.35).abs() < 1e-3 && (straight[1].x - 7.05).abs() < 1e-3);
        let corner = Paths::from([("Wall3_0_1".into(), vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0]])]);
        let bent = pieces(&t, &s, &corner);
        assert_eq!(
            bent.iter().map(|o| (o.x, o.z)).collect::<Vec<_>>(),
            [(2.0, 0.0), (4.0, 2.0)]
        );
        assert_eq!(bent[1].rotation, 0.0);
    }

    #[test]
    fn gate_leaves_meet() {
        let t = BTreeMap::from([
            (0, tower(0.0, 0.0, Some(1))),
            (1, tower(26.0, std::f32::consts::PI, Some(0))),
        ]);
        let o = towers(&t);
        assert_eq!(o.len(), 4);
        let g = gates(&t);
        assert_eq!((g.len(), g[0].ends), (1, [[0.0, 0.0], [26.0, 0.0]]));
        assert_eq!(g[0].leaves, [o[1].clone(), o[3].clone()]);
        assert!((o[1].x + 4.8 - 13.0).abs() < 1e-3 && (o[3].x - 4.8 - 13.0).abs() < 1e-3);
    }

    #[test]
    fn wal_file() {
        let mut b = b"LiOnHeAd".to_vec();
        for (name, data) in [
            ("WallVersion", vec![100, 0, 0, 0]),
            (
                "Wall0_1_2",
                [
                    vec![1, 0, 0, 0],
                    [1f32, 9.0, 2.0]
                        .iter()
                        .flat_map(|f| f.to_le_bytes())
                        .collect(),
                ]
                .concat(),
            ),
        ] {
            let mut n = name.as_bytes().to_vec();
            n.resize(32, 0);
            b.extend(n);
            b.extend((data.len() as u32).to_le_bytes());
            b.extend(data);
        }
        assert_eq!(parse(&b).unwrap()["Wall0_1_2"], [[1.0, 2.0]]);
        b.pop();
        assert!(parse(&b).is_err());
    }
}
