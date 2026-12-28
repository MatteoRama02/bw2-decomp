//! Prova a secco degli script: le funzioni del gioco non esistono ancora e restituiscono zero.

use crate::natives::effect;
use bw2_script::{
    vm::{Host, Stack, Value, Vm},
    Program,
};
use std::{collections::BTreeMap, error::Error, fs};

#[derive(Default)]
struct DryRun(BTreeMap<u32, u32>);

impl Host for DryRun {
    fn call(&mut self, native: u32, stack: &mut Stack) {
        *self.0.entry(native).or_default() += 1;
        let n = effect(native);
        (n..0).for_each(|_| {
            stack.pop();
        });
        (0..n).for_each(|_| stack.push(Value::ZERO));
    }
}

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
    let (mut ended, mut faults, mut host) = (0, 0, DryRun::default());
    for name in &names {
        let mut vm = Vm::new(&program);
        vm.start(name, &[])
            .ok_or_else(|| format!("script {name} assente"))?;
        let result = (0..turns).try_for_each(|_| vm.turn(&mut host));
        if let Err(e) = result {
            faults += 1;
            println!("  {name}: {e}");
        } else if vm.tasks().is_empty() {
            ended += 1;
        } else if script.is_some() {
            vm.tasks()
                .iter()
                .for_each(|t| println!("  in corso: {}", t.script.name));
        }
    }
    let calls: u32 = host.0.values().sum();
    println!("{path}: {} script per {turns} turni, {ended} conclusi, {faults} errori, {calls} chiamate a {} funzioni", names.len(), host.0.len());
    Ok(())
}
