//! Tabelle di `Data/Balance`: una riga per voce, con il nome e i suoi numeri.

use std::collections::HashMap;

/// Tutto ciò che si compra con i Tributi, nell'ordine in cui lo numerano gli script. I primi sono
/// gli edifici, con lo stesso numero del loro sottotipo.
pub const BUILDINGS: [&str; 35] = [
    "A",
    "B",
    "C",
    "D",
    "E",
    "SKYSCRAPER",
    "ALTAR",
    "STORAGE_PIT",
    "CRECHE",
    "SHRINE",
    "TEMPLE",
    "PUB",
    "TOWN_CENTRE",
    "CREATURE_PEN",
    "FIELD",
    "MELEE_ARMOURY",
    "RANGED_ARMOURY",
    "WORKSHOP",
    "STUDY",
    "UNIVERSITY",
    "PRISON",
    "SMELTER",
    "GRANARY",
    "LUMBERMILL",
    "MARKET_POT",
    "MARKET_STATUE",
    "MARKET_PLANT",
    "AMPITHEATRE",
    "GRAVEYARD",
    "OLD_PERSONS_HOME",
    "BATHHOUSE",
    "WALLTOWER_TECH0",
    "WALLTOWER_TECH1",
    "GATEHOUSE",
    "GATEHOUSE_F",
];

/// Righe `NOME<tab>numero<tab>…`; titoli e commenti si saltano.
pub fn rows(text: &str) -> Vec<(&str, Vec<f32>)> {
    let row = |line| {
        let mut cells = str::split(line, '\t').map(str::trim);
        let name = cells.next().filter(|n| !n.is_empty())?;
        let numbers: Vec<f32> = cells.map_while(|c| c.parse().ok()).collect();
        (!name.starts_with("//") && !numbers.is_empty()).then_some((name, numbers))
    };
    text.lines().filter_map(row).collect()
}

/// Tipi di soldato di `GameBalanceArmy.txt`, nell'ordine in cui li numerano gli script: attacco,
/// difesa, salute, portata, avvistamento, vittime per salire di livello e se tira con l'arco.
/// Le colonne non hanno nome: si riconoscono da come cambiano con il livello e con l'arma.
pub fn soldiers(text: &str) -> Vec<[f32; 7]> {
    const COLUMNS: [usize; 7] = [14, 15, 67, 21, 24, 52, 17];
    let known = rows(text)
        .into_iter()
        .filter(|(n, _)| n.starts_with("PLATOON_INFO_"));
    known
        .map(|(_, v)| COLUMNS.map(|c| v.get(c).copied().unwrap_or(1.0)))
        .collect()
}

/// Portata, secondi di carica e dispersione delle catapulte, livello per livello.
pub fn catapults(text: &str) -> Vec<[f32; 3]> {
    let known = rows(text).into_iter();
    known
        .filter(|(n, _)| n.starts_with("CATAPULT_LEVEL_"))
        .map(|(_, v)| [4, 7, 8].map(|c: usize| v.get(c).copied().unwrap_or(1.0)))
        .collect()
}

/// Prezzo, stato iniziale e gruppo di ogni voce di `GameBalanceArtefact.txt`.
pub fn artefacts(text: &str) -> Vec<[f32; 3]> {
    let known = rows(text)
        .into_iter()
        .filter(|(n, _)| n.starts_with("ARTEFACT_"));
    let cell = |r: &[f32], i| r.get(i).copied().unwrap_or(0.0);
    known
        .map(|(_, r)| [cell(&r, 0), cell(&r, 1), cell(&r, 4)])
        .collect()
}

/// Legno, minerale e maestosità degli edifici di un popolo, da `GameBalanceBuilding.txt`.
/// La maestosità è dedotta: è l'unica colonna che cresce dalla baracca all'anfiteatro.
pub fn costs(text: &str, civilisation: &str) -> HashMap<u32, [f32; 3]> {
    let table: HashMap<_, _> = rows(text).into_iter().collect();
    let cost = |(i, name): (usize, &&str)| {
        // Quattro nomi sono scritti in modo diverso dalle altre tabelle.
        let name = match *name {
            "A" | "B" | "C" | "D" | "E" => format!("ABODE_{name}"),
            "STORAGE_PIT" => "VILLAGE_STORE".into(),
            "BATHHOUSE" => "BATH_HOUSE".into(),
            "LUMBERMILL" => "LUMBER_MILL".into(),
            "SHRINE" | "STUDY" => return None,
            _ => (*name).to_owned(),
        };
        let row = table.get(format!("{civilisation}_{name}").as_str())?;
        Some((i as u32, [*row.first()?, *row.get(1)?, *row.get(14)?]))
    };
    BUILDINGS.iter().enumerate().filter_map(cost).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_and_costs_are_read_by_name() {
        let prices = "//Artefact\r\nARTEFACT_ABODE_NUMBER_A\t25000\t1\t1\t1\t1\t0\r\n\
            ARTEFACT_ABODE_NUMBER_B\t0\t2\t1\t1\t3\t0\r\nTOTAL_COST\t99\t\t\r\n";
        let known = artefacts(prices);
        assert_eq!(known, [[25000.0, 1.0, 1.0], [0.0, 2.0, 3.0]]);
        let table = "GREEK_ABODE_C\t320\t0\t4\t80\t8\t4\t7\t2\t8\t2\t14\t0\t1\t1\t2.5\t150\n\
            NORSE_TEMPLE\t1\t2\n\
            GREEK_TEMPLE\t3000\t1500\t35\t85\t20\t10\t20\t0\t20\t0\t55\t0\t1\t1\t5\t50\n";
        let costs = costs(table, "GREEK");
        assert_eq!(costs.len(), 2);
        assert_eq!(
            (costs[&2], costs[&10]),
            ([320.0, 0.0, 2.5], [3000.0, 1500.0, 5.0])
        );
    }
}
