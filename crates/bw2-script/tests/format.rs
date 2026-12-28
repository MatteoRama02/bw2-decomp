use bw2_script::*;

fn sample() -> Program {
    let ins = |opcode, access, data_type, operand| Instruction {
        opcode,
        access,
        data_type,
        operand,
        line: 1,
    };
    Program {
        globals: vec!["Glob\u{e9}".into()],
        code: vec![
            ins(Opcode::Push, 2, 2, 2f32.to_bits()),
            ins(Opcode::Jump, 1, 1, 0),
            ins(Opcode::End, 0, 0, 0),
        ],
        autostart: vec![1],
        scripts: vec![Script {
            name: "Main".into(),
            source_file: "a.txt".into(),
            kind: 1,
            var_offset: 1,
            locals: vec!["Loc".into()],
            entry: 0,
            param_count: 0,
            id: 1,
        }],
        data: b"ciao\0".to_vec(),
        references: vec![[0; 2]; REFERENCE_SLOTS],
        reference_counter: 0,
        global_values: vec![GlobalValue {
            first: 2,
            second: 0,
            name: "Glob\u{e9}".into(),
        }],
    }
}

#[test]
fn round_trip() {
    let b = sample().to_bytes();
    assert_eq!(Program::parse(&b).unwrap(), sample());
}

#[test]
fn every_truncation_is_an_error() {
    let b = sample().to_bytes();
    for n in 0..b.len() {
        assert!(Program::parse(&b[..n]).is_err(), "troncato a {n}");
    }
}

#[test]
fn rejects_trailing_and_bad_header() {
    let mut b = sample().to_bytes();
    b.push(0);
    assert!(matches!(
        Program::parse(&b),
        Err(Error::TrailingBytes { count: 1, .. })
    ));
    assert_eq!(Program::parse(b"NOPE\x0c\0\0\0"), Err(Error::BadMagic));
    assert_eq!(
        Program::parse(b"LHVM\x07\0\0\0"),
        Err(Error::UnsupportedVersion(7))
    );
}

#[test]
fn disassembly_resolves_locals_and_labels() {
    let t = disassemble(&sample());
    assert!(
        t.contains("[Loc]") && t.contains("L0:") && t.contains("script Main"),
        "{t}"
    );
}

#[test]
fn pop_uses_integer_variable_index() {
    let mut p = sample();
    p.code[0].opcode = Opcode::Pop;
    p.code[0].operand = 2;
    assert!(disassemble(&p).contains("[Loc]"));
}
