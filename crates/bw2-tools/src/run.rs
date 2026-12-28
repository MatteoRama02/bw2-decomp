//! Prova degli script senza grafica: le funzioni del gioco non ancora realizzate restituiscono zero.

use bw2_script::{native, vm::TURNS_PER_SECOND, Program};
use bw2_world::{Game, World};
use std::{collections::BTreeMap, error::Error, fs};

/// Esegue uno script, oppure uno alla volta tutti quelli senza parametri.
pub fn run(path: &str, script: Option<&str>, turns: u32) -> Result<(), Box<dyn Error>> {
    let program = Program::parse(&fs::read(path)?)?;
    let names: Vec<&str> = match script {
        Some(name) => vec![name],
        None => program
            .scripts
            .iter()
            .filter(|s| s.param_count == 0)
            .map(|s| s.name.as_str())
            .collect(),
    };
    let (mut ended, mut faults, mut missing) = (0, 0, BTreeMap::<u32, u32>::new());
    for name in &names {
        let mut game = Game::new(&program, World::new([0.0; 3], [0.0, 0.0, 1.0]));
        game.vm
            .start(name, &[])
            .ok_or_else(|| format!("script {name} assente"))?;
        let result = (0..turns).try_for_each(|_| game.advance(1.0 / TURNS_PER_SECOND));
        for (id, n) in &game.world.missing {
            *missing.entry(*id).or_default() += n;
        }
        if let Err(e) = result {
            faults += 1;
            println!("  {name}: {e}");
        } else if game.vm.tasks().is_empty() {
            ended += 1;
        } else if script.is_some() {
            game.vm
                .tasks()
                .iter()
                .for_each(|t| println!("  in corso: {}", t.script.name));
        }
    }
    println!("{path}: {} script per {turns} turni, {ended} conclusi, {faults} errori, {} funzioni mancanti", names.len(), missing.len());
    if script.is_some() {
        for (id, n) in missing {
            println!("  manca {} (x{n})", native(id).map_or("?", |n| n.name));
        }
    }
    Ok(())
}
