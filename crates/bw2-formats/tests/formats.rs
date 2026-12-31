use bw2_formats::{archive::*, container, rle, terrain::Terrain};
use std::io::Cursor;

fn archive(name: &str, offset: u32) -> Vec<u8> {
    let mut b = b"ciao".to_vec();
    let mut r = [0u8; 268];
    r[..name.len()].copy_from_slice(name.as_bytes());
    r[256..260].copy_from_slice(&offset.to_le_bytes());
    r[260..264].copy_from_slice(&4u32.to_le_bytes());
    b.extend(r);
    b.extend(4u32.to_le_bytes());
    b
}

#[test]
fn rle_run_lengths() {
    let mut d = vec![1];
    d.extend((3u32 + 300 + 70000).to_le_bytes());
    d.extend([7, 7, 3, 9, 9, 0, 44, 1, 5, 5, 1]);
    d.extend(70000u32.to_le_bytes());
    let o = rle::decode(&d, 1, 70303).unwrap();
    assert_eq!(
        (o.len(), o[2], o[3], o[302], o[303], o[70302]),
        (70303, 7, 9, 9, 5, 5)
    );
    assert_eq!(rle::decode(&[0, 1, 2, 3, 4], 2, 2).unwrap(), [1, 2, 3, 4]);
}

#[test]
fn rle_rejects_bad_input() {
    let h = [1, 4, 0, 0, 0];
    for tail in [
        &[7u8, 7][..],
        &[7, 7, 200],
        &[7, 7, 1, 1, 0, 0, 0],
        &[7, 7, 4, 9],
        &[],
    ] {
        assert!(
            rle::decode(&[&h[..], tail].concat(), 1, 4).is_err(),
            "{tail:?}"
        );
    }
}

#[test]
fn archive_reads_and_checks_bounds() {
    let mut a = Archive::open(Cursor::new(archive("data\\a.txt", 0))).unwrap();
    let e = a.entries[0].clone();
    assert_eq!(a.read(&e).unwrap(), b"ciao");
    assert!(Archive::open(Cursor::new(archive("a", 1))).is_err());
}

#[test]
fn extraction_never_escapes() {
    for bad in ["..\\a", "\\a", "C:\\a", "a\\..\\..\\b", "a//b", ""] {
        let e = Entry {
            name: bad.into(),
            offset: 0,
            size: 0,
            modified: 0,
        };
        assert!(e.safe_path().is_none(), "{bad}");
    }
}

#[test]
fn container_and_terrain_reject_garbage() {
    assert!(container::parse(b"LiOnHeAdHeader").is_err());
    assert!(Terrain::parse(b"LiOnHeAd").is_err());
    assert!(Terrain::parse(b"").is_err());
}

#[test]
fn map_objects_and_units() {
    use bw2_formats::map::{Map, Object};
    let m = Map::parse("START_CAMERA_POS(1, 2, 3, 4, 5, 6)\r\nCREATE_TREE(0, \"10.5,20\", \"Big Palm Tree\", 0, 3.5, 0.9, 1.0)\r\n\
        CREATE_NAMED_FEATURE(\"1,2\", \"M_Urn\", 1500, 1200, 0)\nCREATE_TREE(0, rotto\nCREATE_TREE(0, \"x\", \"Olive\", 0, 1, 1, 1)\nCREATE_BUILDING(0)\n\
        CREATE_BUILDING(0, \"5,6\", \"AZTEC_ABODE_A\", 2000, 500, 0, 0, 0, 1.0, 0)\n\
        CREATE_BUILDING(0, \"5,6\", \"AZTEC_ABODE_A\", 2000, 500, 0, 0, 0, 0.01, 0)\n\
        CREATE_MOBILE_STATIC(\"1,1\", \"Boh\", 0, 0, 1, 0, 1)");
    let o = |model: &str, x, z, rotation, scale| Object {
        model: model.into(),
        x,
        z,
        rotation,
        scale,
    };
    assert_eq!(
        m.objects,
        [
            o("m_tree_bigpalm", 10.5, 20.0, 3.5, 0.9),
            o("m_urn", 1.0, 2.0, 1.5, 1.2),
            o("m_aztecabodea", 5.0, 6.0, 2.0, 0.5)
        ]
    );
    // I cantieri non si disegnano, ma gli script li trovano.
    let sites: Vec<_> = m.sites.iter().map(|s| (s.kind, s.built, s.x)).collect();
    assert_eq!(
        sites,
        [
            (22, 1.0, 10.5),
            (3, 1.0, 1.0),
            (2, 1.0, 5.0),
            (2, 0.01, 5.0)
        ]
    );
    assert_eq!(
        (m.camera, m.unresolved),
        (
            Some([1.0, 2.0, 3.0, 4.0, 5.0, 6.0]),
            [("Boh".to_owned(), 1)].into()
        )
    );
}

#[test]
fn map_towns_own_buildings_and_fields() {
    use bw2_formats::map::{Map, ABODE, ROCK, TOWN};
    let m = Map::parse(
        "CREATE_TOWN(2, \"10,20\", \"PLAYER_ONE\", \"GREEK\")\n\
        CREATE_BUILDING(2, \"5,6\", \"GREEK_ABODE_CREATURE_PEN\", 0, 1000, 0, 0, 0, 1.0, 0)\n\
        CREATE_BUILDING(2, \"5,6\", \"GREEK_ABODE_A\", 0, 1000, 0, 0, 0, 1.0, 0)\n\
        CREATE_MOBILE_STATIC(\"1,1\", \"Monolith Vertical\", 0, 0, 0, 0, 1)",
    );
    let sites = m.sites.iter().map(|s| (s.kind, s.town, s.building));
    assert_eq!(
        sites.collect::<Vec<_>>(),
        [
            (TOWN, Some(2), None),
            (ABODE, Some(2), Some(13)),
            (ABODE, Some(2), Some(0)),
            (ROCK, None, None),
        ]
    );
}

#[test]
fn model_rejects_garbage() {
    use bw2_formats::model::Model;
    let mut b = b"LiOnHeAdMODEL".to_vec();
    b.resize(40, 0);
    b.extend(200u32.to_le_bytes());
    b.resize(244, 0xff);
    assert!(Model::parse(&b).is_err());
    b[44..48].copy_from_slice(&0x2B00_B1E5u32.to_le_bytes());
    b[48..52].copy_from_slice(&6u32.to_le_bytes());
    b[176..180].copy_from_slice(&2u32.to_le_bytes());
    assert!(Model::parse(&b).is_err());
}

#[test]
fn villagers_belong_to_the_town_above_them() {
    let map = bw2_formats::map::Map::parse(
        "CREATE_TOWN(0, \"1,2\", \"PLAYER_ONE\", \"GREEK\")\n\
         CREATE_TOWN(3, \"5,6\", \"NEUTRAL\", \"NORSE\")\n\
         CREATE_VILLAGER_POS(\"7.5,8\", \"7.5,8\", \"NORSE_HOUSEWIFE\", 22)\n\
         CREATE_VILLAGER_POS(\"7,8\", \"7,8\", \"GREEK_FORESTER\", 9)\n\
         CREATE_VILLAGER_POS(\"7,8\", \"7,8\", \"MARTIAN_FORESTER\", 9)\n",
    );
    let people: Vec<_> = map
        .people
        .iter()
        .map(|p| (p.kind, p.child, p.town))
        .collect();
    assert_eq!(people, [(28, false, Some(3)), (22, true, Some(3))]);
    assert_eq!(map.people[0].at, [7.5, 8.0]);
}

#[test]
fn map_walls_belong_to_a_town_and_scripts_can_find_the_gate() {
    use bw2_formats::map::{Map, ABODE};
    let mut m = Map::parse(
        "CREATE_WALL_CONTAINER(1, 4)\n\
        CREATE_WALL_BUILDING(4, 15, \"10,20\", \"NORSE_ABODE_GATEHOUSE\", 0, 16)\n\
        CREATE_WALL_BUILDING(4, 16, \"36,20\", \"NORSE_ABODE_GATEHOUSE\", 3141, 15)\n\
        CREATE_WALL_BUILDING(4, 14, \"60,20\", \"NORSE_ABODE_WALLTOWER\", 0, 5247)\n\
        CREATE_WALL_SEGMENT(4, 16, 14, 1)",
    );
    m.build_walls(&Default::default());
    assert_eq!(m.walls, [vec![[36.0, 20.0], [60.0, 20.0]]]);
    assert_eq!(m.gates.len(), 1);
    assert_eq!((m.gates[0].1, m.gates[0].0.leaves.len()), (Some(1), 2));
    let gate = m.sites.last().expect("la porta");
    assert_eq!(
        (gate.kind, gate.building, gate.town, gate.x),
        (ABODE, Some(33), Some(1), 23.0)
    );
}

#[test]
fn planned_buildings_wait_in_their_group() {
    let map = bw2_formats::map::Map::parse(
        "CREATE_TOWN_CENTRE(2, \"8,9\", \"MINOR_SETTLEMENT_MONASTERY\", 0, 1000, 0)\n\
         CREATE_PLANNED_BUILDING(3, \"1,2\", \"NORSE_ABODE_A\", 0, 1000, 0, 0, 0, 0)\n\
         CREATE_PLANNED_BUILDING_IN_GROUP(14, \"3,4\", \"JAPANESE_ABODE_B\", 0, 1000, 0, 0, 0, 0, 2)\n",
    );
    let plan = |(group, s): &(u32, bw2_formats::map::Site)| {
        let model = s.objects[0].model.clone();
        (*group, s.town, s.building, s.built, model)
    };
    let plans: Vec<_> = map.plans.iter().map(plan).collect();
    let expected = [
        (0, Some(3), Some(0), 0.0, "m_norseabodea".to_owned()),
        (2, Some(14), Some(1), 0.0, "m_japaneseabodeb".to_owned()),
    ];
    assert_eq!(plans, expected);
    assert_eq!(map.settlements, [2]);
    // Finché nessuno li comincia non sono da disegnare.
    assert_eq!(map.objects.len(), 1);
}

#[test]
fn ore_lodes_say_how_much_they_hold() {
    let map = bw2_formats::map::Map::parse(
        "CREATE_ORE_LODE(\"1,2\", \"Ore Lode Normal\", 820, 880, 30000.0)\n\
         CREATE_ORE_LODE(\"3,4\", \"Ore Lode Infinite\", 0, 1000, 0.0)\n",
    );
    assert_eq!(map.lodes, [([1.0, 2.0], Some(30000.0)), ([3.0, 4.0], None)]);
    assert_eq!(map.objects[0].model, "m_genericorehole");
}
