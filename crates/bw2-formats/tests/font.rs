use bw2_formats::font::Font;

/// Due segni alti 2 pixel: "a" largo 2 e lo spazio, vuoto.
fn font() -> (Vec<u8>, Vec<u8>) {
    let mut met = vec![0; 264];
    met[0] = 2;
    met[260] = 2;
    let glyphs = [
        ('a', 2u16, 1.0f32, 2.0f32, 0u32, 3u32),
        (' ', 0, 1.0, 1.0, 3, 0),
    ];
    for (c, width, before, body, at, size) in glyphs {
        met.extend((c as u16).to_le_bytes());
        met.extend(width.to_le_bytes());
        met.extend([0; 4]);
        for v in [before, body, 0.0] {
            met.extend(v.to_le_bytes());
        }
        met.extend(at.to_le_bytes());
        met.extend(size.to_le_bytes());
    }
    // Un pixel vuoto, due pieni, uno vuoto.
    (met, vec![1, 2, 1])
}

#[test]
fn reads_draws_and_wraps() {
    let (met, fnt) = font();
    let f = Font::parse(&met, &fnt).unwrap();
    assert_eq!(f.glyphs[&97].pixels, [0, 1, 1, 0]);
    assert_eq!(f.measure("a a"), 8.0);
    assert_eq!(f.wrap("a a a", 8.0), ["a a", "a"]);
    let (w, h, pixels) = f.draw(&["a".into()], true);
    assert_eq!((w, h), (5, 2));
    assert_eq!(pixels, [0, 0, 0, 1, 0, 0, 0, 1, 0, 0]);
}

#[test]
fn long_runs_and_broken_files() {
    let (met, fnt) = font();
    assert!(Font::parse(&met, &[255, 1, 0, 2, 1]).is_err());
    assert!(Font::parse(&met, &fnt[..2]).is_err());
    assert!(Font::parse(&met[..290], &fnt).is_err());
    assert!(Font::parse(&[], &[]).is_err());
    let mut long = met.clone();
    long[264 + 24] = 5;
    let f = Font::parse(&long, &[255, 1, 0, 2, 1]).unwrap();
    assert_eq!(f.glyphs[&97].pixels, [0, 1, 1, 0]);
}
