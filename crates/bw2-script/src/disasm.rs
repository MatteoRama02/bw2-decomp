use crate::{Instruction, Opcode, Program, Script};
use std::collections::BTreeSet;
use std::fmt::Write;

fn is_target(i: &Instruction) -> bool {
    matches!(
        i.opcode,
        Opcode::Wait | Opcode::Jump | Opcode::Except | Opcode::Unknown47
    )
}

fn variable(p: &Program, s: Option<&Script>, index: i64) -> String {
    let offset = s.map_or(p.globals.len() as i64, |s| i64::from(s.var_offset));
    let name = if index > offset {
        s.and_then(|s| s.locals.get((index - offset - 1) as usize))
    } else if index > 0 {
        p.globals.get((index - 1) as usize)
    } else {
        None
    };
    name.map_or_else(|| format!("var[{index}]"), |n| format!("[{n}]"))
}

fn operand(p: &Program, s: Option<&Script>, i: &Instruction) -> String {
    match i.opcode {
        _ if is_target(i) => format!("L{}", i.operand),
        Opcode::Call => crate::native(i.operand).map_or_else(
            || format!("native#{}", i.operand),
            |n| format!("{}#{}", n.name, i.operand),
        ),
        Opcode::Run => p
            .scripts
            // Posizione nel file a partire da 1, non identificativo.
            .get((i.operand as usize).wrapping_sub(1))
            .map_or_else(|| format!("script#{}", i.operand), |s| s.name.clone()),
        // POP usa un indice intero, PUSH lo stesso indice codificato come f32.
        Opcode::Pop if i.access == 2 => variable(p, s, i64::from(i.operand)),
        Opcode::Push if i.access == 2 => variable(p, s, f32::from_bits(i.operand) as i64),
        Opcode::Push if matches!(i.data_type, 2 | 3) => format!("{:?}", f32::from_bits(i.operand)),
        Opcode::Push if i.data_type == 7 => {
            format!("&{}", variable(p, s, f32::from_bits(i.operand) as i64))
        }
        Opcode::Push => format!("{}", i.operand as i32),
        _ if i.operand != 0 => format!("{:#x}", i.operand),
        _ => String::new(),
    }
}

pub fn disassemble(p: &Program) -> String {
    let targets: BTreeSet<u32> = p
        .code
        .iter()
        .filter(|i| is_target(i))
        .map(|i| i.operand)
        .collect();
    let mut order: Vec<&Script> = p.scripts.iter().collect();
    order.sort_by_key(|s| s.entry);
    let (mut next, mut current, mut out) = (0, None, String::new());
    for (n, i) in p.code.iter().enumerate() {
        while let Some(s) = order.get(next).filter(|s| s.entry as usize == n) {
            let _ = writeln!(
                out,
                "\nscript {} ; id={} tipo={} parametri={} file={}\n  ; locali: {}",
                s.name,
                s.id,
                s.kind,
                s.param_count,
                s.source_file,
                s.locals.join(", ")
            );
            current = Some(*s);
            next += 1;
        }
        if targets.contains(&(n as u32)) {
            let _ = writeln!(out, "L{n}:");
        }
        let _ = writeln!(
            out,
            "  {n:06} {:<19} a{} t{} {:<32} ; riga {}",
            i.opcode.mnemonic(),
            i.access,
            i.data_type,
            operand(p, current, i),
            i.line
        );
    }
    out
}
