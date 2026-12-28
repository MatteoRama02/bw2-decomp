use bw2_formats::effect::Effects;

fn file() -> Vec<u8> {
    let (values, strings) = (12 + 16, 12 + 16 + 2 * 21);
    let text = b"Fire.VEP\0RED\x00255.0 \x00DRAWABLE NUMBER 0 FILENAME \0a.vep\0";
    let at = |s: &[u8]| (strings + text.windows(s.len()).position(|w| w == s).unwrap()) as u32;
    let mut b: Vec<u8> = [2, 7, 1, 99, at(b"Fire"), 2, values as u32]
        .iter()
        .flat_map(|v: &u32| v.to_le_bytes())
        .collect();
    for (name, value) in [(&b"RED"[..], &b"255"[..]), (b"DRAWABLE", b"a.vep")] {
        for v in [1, at(name), at(value), 0, 0] {
            b.extend(v.to_le_bytes());
        }
        b.push(0);
    }
    b.extend(text);
    b
}

#[test]
fn reads_names_and_values() {
    let effects = Effects::parse(&file()).unwrap();
    let fire = effects.get("FIRE.vep ").unwrap();
    assert_eq!(fire.number("red"), Some(255.0));
    assert_eq!(fire.text("drawable number 0 filename"), Some("a.vep"));
    assert!(effects.get("altro").is_none());
}

#[test]
fn broken_files_are_errors() {
    let b = file();
    for end in 0..b.len() {
        assert!(Effects::parse(&b[..end]).is_err(), "{end}");
    }
    let mut huge = b.clone();
    huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(Effects::parse(&huge).is_err());
}
