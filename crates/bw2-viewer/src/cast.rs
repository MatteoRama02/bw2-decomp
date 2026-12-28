//! Quale modello e quali animazioni usa ogni personaggio creato dagli script.

/// Tipi di oggetto degli script.
const RESOURCE: u32 = 16;
const TREE: u32 = 22;
const FEATURE: u32 = 3;
const VILLAGER: u32 = 4;
const CHILD: u32 = 5;
const ANIMAL: u32 = 6;
const OBJECT: u32 = 8;
const ROCK: u32 = 33;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub model: &'static str,
    pub idle: &'static str,
    pub walk: &'static str,
    /// Per chi va più veloce del passo.
    pub run: &'static str,
}

const fn man(model: &'static str) -> Look {
    Look {
        model,
        idle: "a_p_stand",
        walk: "a_p_walk_male_neutral",
        run: "a_p_run_male_neutral",
    }
}
const fn woman(model: &'static str) -> Look {
    Look {
        model,
        idle: "a_p_stand",
        walk: "a_p_walk_female_neutral",
        run: "a_p_run_female_neutral",
    }
}
const NYMPH: Look = Look {
    model: "s_nymph",
    idle: "a_p_l9islandofnymph_nymph_hovering_idle1",
    walk: "a_nymph_float_forwards_walk",
    run: "a_nymph_float_forwards_walk",
};

/// Popoli nell'ordine del gioco, sette mestieri ciascuno: uomini, donne, bambini.
/// Gli indigeni non hanno modelli propri: quelli greci sono una scelta provvisoria.
const TRIBES: [[[&str; 2]; 3]; 5] = [
    [
        ["s_aztecmalea", "s_aztecmaleb"],
        ["s_aztecfemalea", "s_aztecfemaleb"],
        ["s_aztecboy", "s_aztecgirl"],
    ],
    [
        ["s_japanmalea", "s_japanmaleb"],
        ["s_japanfemalea", "s_japanfemaleb"],
        ["s_japanboy", "s_japangirl"],
    ],
    GREEKS,
    GREEKS,
    [
        ["s_norsemalea", "s_norsemaleb"],
        ["s_norsefemalea", "s_norsefemaleb"],
        ["s_norseboy", "s_norsegirl"],
    ],
];
const GREEKS: [[&str; 2]; 3] = [
    ["s_greekmalea", "s_greekmaleb"],
    ["s_greekfemalea", "s_greekfemaleb"],
    ["s_greekboy", "s_greekgirl"],
];

/// Personaggi con un nome, dal numero 35.
const NAMED: [Look; 44] = [
    NYMPH,
    NYMPH,
    man("s_norsesigved"),
    man("s_norsepriestfenrick"),
    man("s_norsepriestfenrick_stripped"),
    man("s_norsefain"),
    man("s_norsemerrymen01"),
    man("s_norsemerrymen02"),
    man("s_norsemerrymen03"),
    man("s_norsemerrymen04"),
    man("s_norsemerrymen05"),
    man("s_norsemerrymen06"),
    man("s_norsemerrymen07"),
    man("s_norsemerrymen08"),
    man("s_norsemerrymen09"),
    man("s_norsemerrymen10"),
    man("s_norseboysmall"),
    man("s_norserobinhood"),
    man("s_greekpriestdimitriousacolyte"),
    man("s_greekpriestdimitrious"),
    man("s_greekpriesteuronymous"),
    man("s_aztecmessenger"),
    man("s_aztecoilbaron"),
    man("s_norsefell"),
    man("s_greekjailer"),
    man("s_greekboatmaster"),
    man("s_monkyoung"),
    man("s_japantaranaga"),
    man("s_aztecpriesttezozomoc"),
    man("s_japanhiroku"),
    man("s_greekprometheus"),
    man("s_greekinachus"),
    man("s_egyptassassin"),
    man("s_egyptslavedisguise"),
    woman("s_egyptpriestesssanura"),
    man("s_japanboatmaster"),
    woman("s_japanyuka"),
    man("s_monkelder"),
    // Il modello di Black Annis non è fra quelli con scheletro conosciuti.
    woman("s_egyptfemalea"),
    man("s_egyptmalea"),
    man("s_egyptmaleb"),
    woman("s_egyptfemalea"),
    woman("s_egyptfemaleb"),
    man("s_egyptbazmet"),
];

const fn animal(model: &'static str, idle: &'static str, walk: &'static str) -> Look {
    Look {
        model,
        idle,
        walk,
        run: walk,
    }
}
const ANIMALS: [Look; 24] = [
    animal("s_bear", "a_bear_idle1", "a_bear_walk"),
    animal("s_bat", "a_bat_idle", "a_bat_fly"),
    animal("s_crow", "a_crow_birds_idle1", "a_crow_birds_flying"),
    animal("s_dove", "a_dove_birds_idle1", "a_dove_birds_flying"),
    animal("s_pigeon", "a_pigeon_birds_idle1", "a_pigeon_birds_flying"),
    animal("s_raven", "a_raven_birds_idle1", "a_raven_birds_flying"),
    animal(
        "s_seagull",
        "a_seagull_birds_idle1",
        "a_seagull_birds_flying",
    ),
    animal(
        "s_swallow",
        "a_swallow_birds_idle1",
        "a_swallow_birds_flying",
    ),
    animal("s_cattle", "a_cow_idle", "a_cow_walk"),
    animal("s_chicken_n", "a_chicken_idle", "a_chicken_walk"),
    animal("s_dog_n", "a_dog_idle1", "a_dog_walk"),
    animal("s_dolphin", "", ""),
    animal("s_pig", "a_pig_idle", "a_pig_walk"),
    animal("s_rabbit", "a_rabbits_idle", "a_rabbits_walk"),
    animal("s_rat", "a_rat_run", "a_rat_run"),
    animal("s_shark", "", ""),
    animal("s_sheep_n", "a_sheep_idle", "a_sheep_walk"),
    animal("s_tuna", "", ""),
    animal("s_wolf", "a_wolf_idle1", "a_wolf_walk"),
    animal("s_rooster", "a_l3rooster_rooster_idle", "a_chicken_walk"),
    animal(
        "s_sheeppregnant",
        "a_p_l6paternitybirth_pregsheep_sit_loop",
        "",
    ),
    animal(
        "s_sheeplamb",
        "a_p_l6paternitybirth_lambs_idle1",
        "a_sheep_walk",
    ),
    animal("s_camel", "a_camels_idle1", "a_camels_walk"),
    animal("s_llama", "a_llama_idle1", "a_llama_walk"),
];

/// Modelli degli oggetti senza vita, riconosciuti da come li usano gli script.
/// Mancano quelli che resterebbero indovinati.
pub fn prop(kind: u32, sub_kind: u32) -> Option<&'static str> {
    Some(match (kind, sub_kind) {
        (RESOURCE, 0) => "m_genericgrainpile",
        (RESOURCE, 1) => "m_genericwood",
        // L'unico tipo usato sta su un'isola di sole palme.
        (TREE, 7) => "m_tree_palm",
        (FEATURE, 86) => "m_aztec_oilrefinery",
        (FEATURE, 87) => "m_aztec_oilpump",
        (FEATURE, 101) => "m_7samurai_base",
        (FEATURE, 107) => "m_creaturestatue_ape",
        (FEATURE, 108) => "m_creaturestatue_lion",
        (FEATURE, 109) => "m_creaturestatue_wolf",
        (FEATURE, 110) => "m_creaturestatue_cow",
        (FEATURE, 111) => "m_creaturestatue_tiger",
        (FEATURE, 115) => "m_genericcouldron",
        (FEATURE, 118) => "m_genericdugearth_large",
        (OBJECT | ROCK, sub) => match sub {
            0 => "m_boulder_small",
            1 | 48 => "m_boulder_medium",
            2 | 9 | 45 | 85 => "m_boulder_large",
            8 => "m_genericcampfire",
            23 => "m_generic_monolith_vertical",
            30 => "m_greek_tf_barrel01_n",
            // Barili d'olio: le loro cataste usano la texture norrena.
            35 | 49 => "m_norse_tf_barrel01_n",
            36 => "m_greek_tf_urn01_n",
            37 => "m_greek_tf_urn02_n",
            38 => "m_greek_tf_urn03_n",
            39 => "m_greek_tf_urn04_n",
            52 => "m_breakablestones02",
            54 => "m_breakablestones03",
            56 => "m_breakablestones04",
            122 => "m_greek_fence4_n",
            _ => return None,
        },
        _ => return None,
    })
}

/// Aspetto alternativo degli indigeni della cascata: 0 per il bambino, 1 per l'adulto. Lo dicono
/// i nomi delle variabili dello script, l'unico che lo usa.
pub fn variant(number: u32, id: u32) -> Option<Look> {
    match number {
        0 => look(CHILD, 17, id),
        _ => look(VILLAGER, 17, id),
    }
}

/// `id` distingue due personaggi uguali, per alternare le varianti.
pub fn look(kind: u32, sub_kind: u32, id: u32) -> Option<Look> {
    let sub = sub_kind as usize;
    let variant = (id % 2) as usize;
    match kind {
        ANIMAL => ANIMALS.get(sub).copied(),
        VILLAGER | CHILD if sub < 35 => {
            let [men, women, children] = TRIBES[sub / 7];
            // In ogni popolo il primo mestiere è la casalinga.
            let female = sub % 7 == 0;
            Some(match (kind == CHILD, female) {
                (true, _) => man(children[usize::from(female)]),
                (_, true) => woman(women[variant]),
                (_, false) => man(men[variant]),
            })
        }
        VILLAGER | CHILD => NAMED.get(sub - 35).copied(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_match_the_game() {
        let model = |kind, sub| look(kind, sub, 0).map(|l| l.model);
        assert_eq!(model(VILLAGER, 24), Some("s_greekmalea"));
        assert_eq!(model(VILLAGER, 28), Some("s_norsefemalea"));
        assert_eq!(model(CHILD, 21), Some("s_greekgirl"));
        assert_eq!(model(VILLAGER, 41), Some("s_norsemerrymen01"));
        assert_eq!(model(VILLAGER, 64), Some("s_japanhiroku"));
        assert_eq!(model(VILLAGER, 72), Some("s_monkelder"));
        assert_eq!(model(VILLAGER, 78), Some("s_egyptbazmet"));
        assert_eq!(model(ANIMAL, 18), Some("s_wolf"));
        assert_eq!((model(VILLAGER, 79), model(1, 0)), (None, None));
    }
}
