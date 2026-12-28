mod assets;
mod run;

use bw2_script::{disassemble, Opcode, Program};
use std::{collections::BTreeMap, env, error::Error, fs, path::Path, process::ExitCode};

const USAGE: &str = "uso:
  bw2-tools check FILE.chl...
  bw2-tools disasm FILE.chl USCITA.txt
  bw2-tools run FILE.chl [SCRIPT]
  bw2-tools list Everything.stuff
  bw2-tools extract Everything.stuff FILTRO CARTELLA
  bw2-tools model FILE.bwm...
  bw2-tools animations FILE.al...
  bw2-tools terrain FILE.ter USCITA.png";

fn check(path: &Path) -> Result<(), Box<dyn Error>> {
    let bytes = fs::read(path)?;
    let p = Program::parse(&bytes)?;
    if p.to_bytes() != bytes {
        return Err("la riscrittura non coincide con l'originale".into());
    }
    let len = p.code.len() as u32;
    let bad_entry = p.scripts.iter().filter(|s| s.entry >= len).count();
    let bad_jump = p
        .code
        .iter()
        .filter(|i| {
            matches!(
                i.opcode,
                Opcode::Wait | Opcode::Jump | Opcode::Except | Opcode::Unknown47
            ) && i.operand >= len
        })
        .count();
    let scripts = 1..=p.scripts.len() as u32;
    let bad_run = p
        .code
        .iter()
        .filter(|i| i.opcode == Opcode::Run && !scripts.contains(&i.operand))
        .count();
    let unresolved = disassemble(&p).matches("var[").count();
    let mut natives = BTreeMap::new();
    p.code
        .iter()
        .filter(|i| i.opcode == Opcode::Call)
        .for_each(|i| *natives.entry(i.operand).or_insert(0u32) += 1);
    println!("OK {} istruzioni={} script={} globali={} native={} | anomalie: ingressi={bad_entry} salti={bad_jump} run={bad_run} variabili={unresolved}",
        path.file_name().unwrap_or_default().to_string_lossy(), p.code.len(), p.scripts.len(), p.globals.len(), natives.len());
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result: Result<(), Box<dyn Error>> =
        match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            ["check", ref files @ ..] if !files.is_empty() => files
                .iter()
                .try_for_each(|f| check(Path::new(f)).map_err(|e| format!("{f}: {e}").into())),
            ["disasm", input, output] => (|| {
                let p = Program::parse(&fs::read(input)?)?;
                fs::write(output, disassemble(&p))?;
                Ok(())
            })(),
            ["run", file] => run::run(file, None, 600),
            ["run", file, script] => run::run(file, Some(script), 600),
            ["list", archive] => assets::list(archive),
            ["extract", archive, filter, output] => assets::extract(archive, filter, output),
            ["model", ref files @ ..] if !files.is_empty() => assets::models(files),
            ["animations", ref files @ ..] if !files.is_empty() => assets::animations(files),
            ["terrain", input, output] => assets::terrain(input, output),
            _ => Err(USAGE.into()),
        };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("errore: {e}");
            ExitCode::FAILURE
        }
    }
}
