//! File inventati, con la stessa forma di quelli dei consiglieri.

use bw2_formats::{
    anim::{Library, IDENTITY},
    creature::{library, model},
};

#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn signed() -> Self {
        let mut b = Self::default();
        b.name("LiOnHeAdhelpdude", 40);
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

/// Due ossa: a riposo la radice ha y e z scambiate, e il figlio sta a un metro da lei.
/// In due fotogrammi la radice avanza di `advance`.
fn skeleton(advance: f32) -> Vec<u8> {
    let turned = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0];
    let still = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let mut b = Bytes::signed();
    b.u(&[0, 0, 2, 0, 0, 1, u32::MAX, 0]);
    b.u(&[1, u32::MAX, u32::MAX, u32::MAX, 0]);
    for (rotation, shift) in [
        (turned, [0.0; 3]),
        (still, [1.0, 0.0, 0.0]),
        (turned, [0.0; 3]),
        (turned, [1.0, 0.0, 0.0]),
        // Le inverse: y e z scambiate, e il figlio torna all'origine.
        (turned, [0.0; 3]),
        (turned, [-1.0, 0.0, 0.0]),
    ] {
        b.f(&rotation);
        b.f(&shift);
    }
    let start = b.0.len();
    b.u(&[4076, 9]);
    b.name("obj/a_prova.lhqa", 64);
    b.u(&[3, 0, 0, 0, 0, 0, 2, 2]);
    b.f(&[30.0, 0.0, 0.0]);
    b.0.resize(start + 144, 0);
    // Blocco facoltativo vuoto, poi le ossa in movimento: solo la radice si sposta.
    b.0.resize(b.0.len() + 16, 0);
    b.u(&[0, 1, 0, 0, 0, 0, 1, 0, 0, 0]);
    b.f(&[0.0, 0.0, advance, 0.0, 0.0, 0.0]);
    b.f(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
    b.f(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    b.short(&[0, 0, 32767]);
    b.0
}

#[test]
fn a_figure_with_mirrored_bones_stands_up() {
    let l = library(&skeleton(0.0)).unwrap();
    assert_eq!((l.bones[0].parent, l.bones[1].parent), (None, Some(0)));
    assert_eq!(l.clips[0].name, "a_prova");
    assert_eq!(l.pose(&l.clips[0], 0.0), [IDENTITY; 2]);
}

#[test]
fn a_walk_stays_in_place_and_tells_how_far_it_goes() {
    let l = library(&skeleton(-3.0)).unwrap();
    let c = &l.clips[0];
    assert!(c.cyclic);
    assert!((c.distance - 3.0).abs() < 1e-3, "{}", c.distance);
    let end = l.pose(c, 1.0 / c.rate);
    assert!(end[1][2][3].abs() < 1e-3, "{end:?}");
}

#[test]
fn hand_and_creatures_have_two_more_numbers() {
    let same = library(&skeleton(0.0)).unwrap();
    let pose = |l: &Library| l.pose(&l.clips[0], 0.0);
    for kind in [b"Hand\0\0\0\0", b"Creature"] {
        let mut b = skeleton(0.0);
        b[8..16].copy_from_slice(kind);
        b.splice(48..48, [0; 8]);
        let l = library(&b).unwrap();
        assert_eq!((l.bones.len(), l.clips.len()), (2, 1));
        assert_eq!(pose(&l), pose(&same));
    }
}

#[test]
fn broken_files_are_refused() {
    for size in 0..skin().len() {
        assert!(model(&skin()[..size]).is_err(), "{size}");
    }
    let whole = skeleton(0.0);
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
