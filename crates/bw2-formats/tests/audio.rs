use bw2_formats::{
    sound::{Bank, Coding, Wave},
    text,
};
use std::io::Cursor;

fn words(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn wav() -> Vec<u8> {
    let mut b = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
    b.extend(words(&[16, 0x0001_0001, 22050, 44100, 0x0010_0002]));
    b.extend(b"data");
    b.extend(words(&[4, 0x0002_0001]));
    b
}

fn block(out: &mut Vec<u8>, name: &str, data: &[u8]) {
    let mut header = [0; 32];
    header[..name.len()].copy_from_slice(name.as_bytes());
    out.extend(header);
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
}

fn bank() -> Vec<u8> {
    let wav = wav();
    // Il primo posto è vuoto, come in alcune banche originali.
    let mut table = vec![0; 4 + 652 * 2];
    let second = &mut table[4 + 652..];
    second[268..272].copy_from_slice(&(wav.len() as u32).to_le_bytes());
    second[300..304].copy_from_slice(&24u32.to_le_bytes());
    let mut names = words(&[1, 4]);
    names.extend(b"Bang");
    names.extend(words(&[2, 1, 2]));
    let mut out = b"LiOnHeAd".to_vec();
    block(&mut out, "LHAudioWaveData", &wav);
    block(&mut out, "LHAudioBankSampleTable", &table);
    block(&mut out, "LHAudioBankCriteiaInfo", &names);
    out
}

#[test]
fn bank_finds_a_sound_by_name() {
    let mut bank = Bank::open(Cursor::new(bank())).unwrap();
    assert_eq!(bank.names["bang"], [1]);
    let sample = bank.samples[1].unwrap();
    assert_eq!(sample.seconds, wav().len() as f32 / 24.0);
    let bytes = bank.read(sample).unwrap();
    let wave = Wave::parse(&bytes).unwrap();
    assert_eq!(
        (wave.coding, wave.channels, wave.rate),
        (Coding::Pcm16, 1, 22050)
    );
    assert_eq!(wave.data, [1, 0, 2, 0]);
}

#[test]
fn text_keeps_name_words_and_speaker() {
    let mut b = words(&[0, 0, 24, 1, 0, 0]);
    b.extend(words(&[7, 45, 48, 48, 54]));
    b.push(255);
    b.extend(b"AB\0");
    b.extend("Sì".encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    b.extend(b"ME\0");
    let lines = text::parse(&b).unwrap();
    assert_eq!(
        (&*lines[0].name, &*lines[0].text, &*lines[0].speaker),
        ("AB", "Sì", "ME")
    );
}

#[test]
fn cut_files_never_panic() {
    let whole = bank();
    for n in 0..whole.len() {
        let _ = Bank::open(Cursor::new(&whole[..n]));
    }
    let wav = wav();
    for n in 0..wav.len() {
        let _ = Wave::parse(&wav[..n]);
    }
    let b = words(&[0, 0, 24, 1, 0, 0, 7, 45, 48, 48, 900, 255]);
    for n in 0..b.len() {
        assert!(text::parse(&b[..n]).is_err());
    }
}
