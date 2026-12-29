//! Dai nomi usati nelle mappe ai file dei modelli.
//!
//! Il gioco non include una tabella leggibile: la corrispondenza è ricostruita
//! dai nomi dei file. I casi dubbi restano `None`.

const CIVILISATIONS: [&str; 5] = ["aztec", "egyptian", "greek", "japanese", "norse"];

/// Modelli (senza estensione) che compongono un oggetto.
pub fn models(name: &str) -> Option<Vec<String>> {
    let name = name.to_lowercase();
    if let Some(wonder) = name.strip_prefix("abode_epic_wonder_") {
        return Some(vec![format!("m_wonder{wonder}")]);
    }
    if let Some((civ, kind)) = name
        .strip_prefix("abode_embellish_")
        .and_then(|n| n.split_once('_'))
    {
        return embellishment(civ, kind).map(|m| vec![m]);
    }
    // Tre popoli hanno un centro piccolo; che il monastero sia quello giapponese è un'ipotesi.
    match name.as_str() {
        "minor_settlement_aztec" => return Some(vec!["m_aztectowncentre_minor".into()]),
        "minor_settlement_monastery" => return Some(vec!["m_japanesetowncentre_minor".into()]),
        _ => {}
    }
    if let Some((civ, kind)) = name.split_once("_abode_") {
        return building(civ, kind);
    }
    prop(&name).map(|m| vec![m])
}

fn building(civ: &str, kind: &str) -> Option<Vec<String>> {
    let suffix = match kind {
        "a" | "b" | "c" | "d" | "e" if civ == "greek" => format!("abode_{kind}"),
        "a" | "b" | "c" | "d" | "e" => format!("abode{kind}"),
        "pub" => "inn".into(),
        "storage_pit" => "storagepit".into(),
        "town_centre" => "towncentre".into(),
        "melee_armoury" => "barracks_melee".into(),
        "ranged_armoury" if civ == "greek" => "barracks_archer".into(),
        "ranged_armoury" => "barracks_archery".into(),
        "market_plant" => "market_flower".into(),
        "old_persons_home" => "retirement".into(),
        "ampitheatre" => "amphitheatre".into(),
        "lumbermill" if civ == "norse" => "_lumbermill".into(),
        "university" if civ == "aztec" => "study".into(),
        // Per il tempio greco non c'è un file con quel nome.
        "temple" if civ == "greek" => return None,
        "lumbermill" => return Some(vec!["m_generic_lumbermill".into()]),
        "granary" | "prison" | "creche" | "smelter" | "temple" | "university" | "bathhouse"
        | "market_pot" | "market_statue" | "altar" | "graveyard" => kind.into(),
        "creature_pen" => return Some(vec!["m_creaturepen".into()]),
        _ => return None,
    };
    Some(vec![format!("m_{civ}{suffix}")])
}

fn embellishment(civ: &str, kind: &str) -> Option<String> {
    Some(match (civ, kind) {
        ("greek", "well") => "m_greek_embellishmentwell".into(),
        ("greek", "fountain") => "m_greek_mfountain_g".into(),
        ("greek", "column") => "m_greekbeautificationcolumnstatue".into(),
        ("japanese", "garden") => "m_japanesebeautificationgarden".into(),
        (_, "fountain_evil") => format!("m_{civ}beautificationfountain"),
        (_, "statue" | "fountain" | "shrine") => format!("m_{civ}beautification{kind}neutral"),
        _ => return None,
    })
}

fn prop(name: &str) -> Option<String> {
    let name = name
        .replace("japenese", "japanese")
        .replace("street light", "streetlight");
    let words: Vec<&str> = name.split_whitespace().collect();
    Some(match words[..] {
        ["rock", shape, size] => format!("m_rock_{shape}_{size}"),
        ["ore", "rock", size] => format!("m_orerock_{size}"),
        [size, "norse", "rock"] => {
            let short = match size {
                "small" => "sm",
                "medium" => "md",
                "large" => "lg",
                _ => return None,
            };
            format!("m_rock_{short}_norse_n")
        }
        ["moai", mood] => format!("m_moai_{mood}"),
        ["monolith", way] => format!("m_generic_monolith_{way}"),
        ["round", "rock", size] => format!("m_boulder_{size}"),
        // L'unica scala fra i modelli è quella greca.
        ["japanese", "ladder"] => "m_greek_tf_ladder_n".into(),
        ["nutoil", "barrel"] => "m_norse_tf_barrel01_n".into(),
        ["plant", "normal"] => "m_foliage_plantnormal".into(),
        ["bonfire"] => "m_generic_bonfire".into(),
        ["palm", "stump"] => "m_foliage_palmstump".into(),
        ["norse", "graveyard"] => "m_landmark_norsegraveyard".into(),
        ["greek", "washing", "line"] => "m_greek_tf_washing_n".into(),
        ["greek", "barrow"] => "m_greek_tf_barrow_n".into(),
        ["streetlight", kind @ ("wood" | "brass")] => format!("m_greek_tf_streetlight{kind}_n"),
        ["streetlight", civ] | [civ, "streetlight"] if CIVILISATIONS.contains(&civ) => {
            format!("m_{civ}streetlight")
        }
        [civ, "wall", kind, angle] if CIVILISATIONS.contains(&civ) => {
            format!("m_{civ}_tf_wall0{kind}_{angle}_n")
        }
        [civ, thing, number] if CIVILISATIONS.contains(&civ) && number.len() == 1 => {
            format!("m_{civ}_tf_{thing}0{number}_n")
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::models;

    #[test]
    fn known_names() {
        let one = |n: &str| models(n).map(|m| m.join("+"));
        for (name, model) in [
            ("GREEK_ABODE_A", "m_greekabode_a"),
            ("AZTEC_ABODE_A", "m_aztecabodea"),
            ("NORSE_ABODE_PUB", "m_norseinn"),
            ("ABODE_EPIC_WONDER_SIREN", "m_wondersiren"),
            (
                "ABODE_EMBELLISH_AZTEC_STATUE",
                "m_aztecbeautificationstatueneutral",
            ),
            ("AZTEC_ABODE_UNIVERSITY", "m_aztecstudy"),
            ("GREEK_ABODE_UNIVERSITY", "m_greekuniversity"),
            ("NORSE_ABODE_LUMBERMILL", "m_norse_lumbermill"),
            ("NutOil Barrel", "m_norse_tf_barrel01_n"),
            ("Round Rock Large", "m_boulder_large"),
            ("Rock Sharp Small", "m_rock_sharp_small"),
            ("Norse Wall 4 180", "m_norse_tf_wall04_180_n"),
            ("Japenese bench 2", "m_japanese_tf_bench02_n"),
            ("StreetLight Norse", "m_norsestreetlight"),
        ] {
            assert_eq!(one(name).as_deref(), Some(model), "{name}");
        }
        assert_eq!(one("GREEK_ABODE_FIELD"), None);
        assert_eq!(one(""), None);
    }
}
