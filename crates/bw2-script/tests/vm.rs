use bw2_script::{vm::*, *};

/// Registra le chiamate: la funzione N prende un valore.
#[derive(Default)]
struct Log(Vec<(u32, f32)>);
impl Host for Log {
    fn call(&mut self, native: u32, stack: &mut Stack) {
        self.0.push((native, stack.pop().as_f32()));
    }
}

type Code = Vec<(Opcode, u32, u32, u32)>;

/// Ogni script: nome, parametri, variabili locali, codice con indirizzi relativi all'inizio.
fn program(scripts: Vec<(&str, u32, usize, Code)>) -> Program {
    let (mut code, mut list) = (Vec::new(), Vec::new());
    for (n, (name, params, locals, body)) in scripts.into_iter().enumerate() {
        let entry = code.len() as u32;
        list.push(Script {
            name: name.into(),
            source_file: String::new(),
            kind: 1,
            var_offset: 1,
            locals: vec!["v".into(); locals],
            entry,
            param_count: params,
            // Volutamente diverso dalla posizione, come nei file veri.
            id: n as u32 + 2,
        });
        for (opcode, access, data_type, operand) in body {
            let jumps = matches!(
                opcode,
                Opcode::Jump | Opcode::Wait | Opcode::Except | Opcode::Unknown47
            );
            code.push(Instruction {
                opcode,
                access,
                data_type,
                operand: if jumps { operand + entry } else { operand },
                line: 0,
            });
        }
    }
    Program {
        globals: vec!["g".into()],
        code,
        autostart: vec![],
        scripts: list,
        data: vec![],
        references: vec![[0; 2]; REFERENCE_SLOTS],
        reference_counter: 0,
        global_values: vec![],
    }
}

fn f(v: f32) -> u32 {
    v.to_bits()
}
use Opcode::*;

fn run(p: &Program, name: &str, turns: usize) -> (Vec<(u32, f32)>, usize) {
    let (mut vm, mut log) = (Vm::new(p), Log::default());
    vm.start(name, &[]).unwrap();
    for _ in 0..turns {
        vm.turn(&mut log).unwrap();
    }
    (log.0, vm.tasks().len())
}

#[test]
fn arguments_arrive_in_order_and_run_waits() {
    let p = program(vec![
        (
            "main",
            0,
            0,
            vec![
                (Push, 1, 2, f(1.0)),
                (Push, 1, 2, f(2.0)),
                (Run, 1, 1, 2),
                (Push, 1, 2, f(9.0)),
                (Call, 1, 0, 5),
                (End, 0, 0, 0),
            ],
        ),
        (
            "child",
            2,
            2,
            vec![
                (Pop, 2, 2, 2),
                (Pop, 2, 2, 3),
                (Push, 2, 7, f(2.0)),
                (Call, 1, 0, 7),
                (Push, 2, 7, f(3.0)),
                (Call, 1, 0, 8),
                (End, 0, 0, 0),
            ],
        ),
    ]);
    assert_eq!(run(&p, "main", 6), (vec![(7, 1.0), (8, 2.0), (5, 9.0)], 0));
}

#[test]
fn sleep_lasts_ten_turns_per_second() {
    let p = program(vec![(
        "main",
        0,
        0,
        vec![
            (Push, 1, 2, f(1.0)),
            (Sleep, 1, 2, 0),
            (Wait, 1, 1, 0),
            (Push, 1, 2, 0),
            (Call, 1, 0, 1),
            (End, 0, 0, 0),
        ],
    )]);
    assert_eq!(run(&p, "main", 10).0.len(), 0);
    assert_eq!(run(&p, "main", 11).0.len(), 1);
}

#[test]
fn arrays_and_counted_loops() {
    // for i in 0..3 { a[i] = i * 2 }; stampa(a[2]) con i = var 2, a = var 3..5
    let p = program(vec![(
        "main",
        0,
        4,
        vec![
            (Push, 2, 7, f(2.0)),
            (Push, 1, 2, f(3.0)),
            (Lt, 1, 2, 0),
            (Wait, 2, 1, 19),
            (Push, 2, 7, f(2.0)),
            (Push, 1, 7, f(3.0)),
            (RefAndOffsetPush, 2, 7, 0),
            (Pop, 1, 1, 0),
            (Push, 2, 7, f(2.0)),
            (Push, 1, 2, f(2.0)),
            (Times, 1, 2, 0),
            (RefAndOffsetPop, 2, 2, 0),
            (Push, 1, 2, 0),
            (Push, 1, 7, f(2.0)),
            (RefAndOffsetPush, 2, 7, 0),
            (Push, 1, 2, f(1.0)),
            (Add, 1, 2, 0),
            (RefAndOffsetPop, 2, 2, 0),
            (Unknown47, 1, 1, 0),
            (Push, 2, 7, f(2.0)),
            (Push, 1, 2, f(3.0)),
            (Eq, 1, 2, 0),
            (Wait, 2, 1, 0),
            (Push, 1, 2, f(2.0)),
            (Push, 1, 2, f(3.0)),
            (Add, 1, 2, 0),
            (RefPush, 2, 7, 0),
            (Call, 1, 0, 1),
            (End, 0, 0, 0),
        ],
    )]);
    assert_eq!(run(&p, "main", 1), (vec![(1, 4.0)], 0));
}

#[test]
fn handler_runs_every_turn_and_can_break_out() {
    // Il corpo gira per sempre; il gestore conta i turni e al terzo interrompe.
    let p = program(vec![(
        "main",
        0,
        1,
        vec![
            (Except, 1, 1, 3),
            (EndExcept, 2, 1, 0),
            (Jump, 1, 1, 2),
            (Push, 2, 7, f(2.0)),
            (Push, 1, 2, f(1.0)),
            (Add, 1, 2, 0),
            (Pop, 2, 2, 2),
            (Push, 2, 7, f(2.0)),
            (Push, 1, 2, f(3.0)),
            (Geq, 1, 2, 0),
            (Wait, 2, 1, 15),
            (BrkExcept, 1, 1, 0),
            (Push, 2, 7, f(2.0)),
            (Call, 1, 0, 1),
            (End, 0, 0, 0),
            (FailExcept, 1, 1, 0),
        ],
    )]);
    assert_eq!(run(&p, "main", 3).0, []);
    assert_eq!(run(&p, "main", 5), (vec![(1, 3.0)], 0));
}

#[test]
fn faults_are_reported() {
    let p = program(vec![
        ("loop", 0, 0, vec![(Jump, 2, 1, 0)]),
        ("var", 0, 0, vec![(Push, 2, 7, f(500.0))]),
        ("op", 0, 0, vec![(Power, 1, 2, 0)]),
    ]);
    let fault = |name| {
        let mut vm = Vm::new(&p);
        vm.start(name, &[]).unwrap();
        vm.turn(&mut Log::default()).unwrap_err()
    };
    assert_eq!(
        fault("loop"),
        Fault::Runaway {
            script: "loop".into()
        }
    );
    assert_eq!(fault("var"), Fault::BadVariable { index: 500, at: 1 });
    assert_eq!(
        fault("op"),
        Fault::Unsupported {
            opcode: Power,
            at: 2
        }
    );
    assert!(Vm::new(&p).start("nessuno", &[]).is_none());
}
