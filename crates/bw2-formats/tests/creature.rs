//! File inventati, con la stessa forma di quelli dei consiglieri.

use bw2_formats::creature::{library, model};

#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn signed() -> Self {
        let mut b = Self::default();
        b.name("LiOnHeAdCreature", 40);
        b
    }
    fn u(&mut self, values: &[u32]) {
        for v in values {
            self.0.extend(v.to_le_bytes());
        }
    }
    fn short(&mut self, values: &[u16]) {
        for v in values {
            self.0.extend(v.to_le_bytes());
        }
    }
    fn f(&mut self, values: &[f32]) {
        for v in values {
            self.0.extend(v.to_le_bytes());
        }
    }
    fn name(&mut self, text: &str, size: usize) {
        let end = self.0.len() + size;
        self.0.extend(text.bytes());
        self.0.resize(end, 0);
    }
}

fn skin() -> Vec<u8> {
    let mut b = Bytes::signed();
    b.u(&[12, 0, 1, 3]);
    b.name("scheda", 36);
    b.u(&[1, 1]);
    b.name("corpo", 128);
    b.name("immagine.dds", 384);
    // Un gruppo con le ossa 2 e 1, e una striscia di quattro vertici.
    b.u(&[1, 2, 2, 1, 0, 4, 4]);
    b.short(&[0, 1, 2, 3]);
    b.u(&[28, 28 * 4]);
    for (i, u) in [0.0, 0.25, 0.5, 0.75].into_iter().enumerate() {
        b.f(&[u, 0.5]);
        b.short(&[0, 3, 0, 0]);
        let w = i as f32 / 4.0;
        b.f(&[1.0 - w, w, 0.0]);
    }
    b.name("base", 32);
    b.u(&[24, 24 * 4]);
    for p in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
        b.f(&[p[0], p[1], 5.0, 0.0, 0.0, 1.0]);
    }
    b.name("", 32);
    b.0
}

#[test]
fn strips_become_triangles_with_their_own_bones() {
    let m = model(&skin()).unwrap();
    assert_eq!(m.bone_count, 3);
    assert_eq!(m.materials[0].diffuse, "immagine.dds");
    assert_eq!(m.indices, [0, 2, 1, 1, 2, 3]);
    assert_eq!(m.meshes[0].parts[0].indices, 0..6);
    assert_eq!(m.vertices[3].position, [1.0, 1.0, 5.0]);
    assert_eq!(m.skin[1].bones, [2, 1, 2, 0]);
    assert_eq!(m.skin[1].weights, [0.75, 0.25, 0.0, 0.0]);
    // La seconda metà dell'immagine è lo specchio della prima.
    let u: Vec<f32> = m.vertices.iter().map(|v| v.uv[0]).collect();
    assert_eq!(u, [0.0, 0.5, 1.0, 0.5]);
}

/// Due ossa: la radice è animata con x in alto, e il figlio sta a un metro da lei.
fn skeleton() -> Vec<u8> {
    let turned = [0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let still = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let mut b = Bytes::signed();
    b.u(&[0, 0, 2, 0, 0, 1, u32::MAX, 0]);
    b.u(&[1, u32::MAX, u32::MAX, u32::MAX, 0]);
    for (rotation, shift) in [
        (turned, [0.0; 3]),
        (still, [1.0, 0.0, 0.0]),
        (turned, [0.0; 3]),
        (turned, [0.0, 1.0, 0.0]),
        // Le inverse: x e y scambiate, e il figlio torna all'origine.
        (turned, [0.0; 3]),
        (turned, [-1.0, 0.0, 0.0]),
    ] {
        b.f(&rotation);
        b.f(&shift);
    }
    let start = b.0.len();
    b.u(&[4076, 9]);
    b.name("obj/a_prova.lhqa", 64);
    b.u(&[3, 0, 0, 0, 0, 0, 2, 1]);
    b.f(&[30.0, 0.0, 0.0]);
    b.0.resize(start + 144, 0);
    // Blocco facoltativo vuoto, nessun osso in movimento oltre il primo fotogramma.
    b.0.resize(b.0.len() + 16 + 64, 0);
    b.f(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
    b.f(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    b.0
}

#[test]
fn a_figure_animated_with_other_axes_stands_up() {
    let l = library(&skeleton()).unwrap();
    assert_eq!((l.bones[0].parent, l.bones[1].parent), (None, Some(0)));
    assert_eq!(l.clips[0].name, "a_prova");
    let still = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ];
    assert_eq!(l.pose(&l.clips[0], 0.0), [still, still]);
}

#[test]
fn the_hand_has_two_more_numbers() {
    let mut hand = skeleton();
    hand[8..12].copy_from_slice(b"Hand");
    hand.splice(48..48, [0; 8]);
    let (hand, same) = (library(&hand).unwrap(), library(&skeleton()).unwrap());
    assert_eq!((hand.bones.len(), hand.clips.len()), (2, 1));
    let pose = |l: &bw2_formats::anim::Library| l.pose(&l.clips[0], 0.0);
    assert_eq!(pose(&hand), pose(&same));
}

#[test]
fn broken_files_are_refused() {
    for size in 0..skin().len() {
        assert!(model(&skin()[..size]).is_err(), "{size}");
    }
    let whole = skeleton();
    for size in 0..whole.len() {
        // Senza la parte finale può mancare l'animazione, ma niente deve rompersi.
        if let Ok(l) = library(&whole[..size]) {
            assert!(l.clips.is_empty(), "{size}");
        }
    }
    // Un osso che non esiste, e un vertice che non esiste.
    for at in [
        40 + 16 + 36 + 4 + 4 + 512 + 8,
        40 + 16 + 36 + 4 + 4 + 512 + 28,
    ] {
        let mut b = skin();
        b[at] = 200;
        assert!(model(&b).is_err());
    }
}
