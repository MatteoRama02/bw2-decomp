//! Musica, voci e suoni: li trova nella cartella del gioco, li decodifica e li mescola.

use crate::{play::spoken, Result};
use bw2_formats::{
    sound::{Bank, Coding, Wave},
    text::{self, Line},
};
use bw2_world::Sound;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::Cursor,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};
use symphonia::core::{
    audio::SampleBuffer, errors::Error as DecodeError, formats::FormatReader,
    io::MediaSourceStream, probe::Hint,
};

const MUSIC_GAIN: f32 = 0.45;
const EFFECT_GAIN: f32 = 0.7;
/// Distanza a cui un suono è sceso a metà.
const HALF_DISTANCE: f32 = 60.0;

pub struct Clip {
    channels: usize,
    rate: u32,
    samples: Vec<i16>,
}

/// Decodifica un file Ogg Vorbis o un flusso MPEG.
fn decode(bytes: Vec<u8>, extension: &str) -> Result<Clip> {
    let source = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(extension);
    let probe = symphonia::default::get_probe();
    let options = (&Default::default(), &Default::default());
    let mut reader = probe.format(&hint, source, options.0, options.1)?.format;
    let track = reader.default_track().ok_or("nessuna traccia audio")?;
    let codecs = symphonia::default::get_codecs();
    let mut decoder = codecs.make(&track.codec_params, &Default::default())?;
    let mut clip = Clip {
        channels: 0,
        rate: 0,
        samples: Vec::new(),
    };
    while let Some(packet) = next_packet(&mut *reader)? {
        let decoded = match decoder.decode(&packet) {
            // Un blocco rovinato non ferma il resto.
            Err(DecodeError::DecodeError(_)) => continue,
            other => other?,
        };
        let spec = *decoded.spec();
        (clip.channels, clip.rate) = (spec.channels.count(), spec.rate);
        let mut buffer = SampleBuffer::<i16>::new(decoded.capacity() as u64, spec);
        buffer.copy_interleaved_ref(decoded);
        clip.samples.extend(buffer.samples());
    }
    if clip.samples.is_empty() {
        return Err("audio vuoto".into());
    }
    Ok(clip)
}

fn next_packet(reader: &mut dyn FormatReader) -> Result<Option<symphonia::core::formats::Packet>> {
    match reader.next_packet() {
        Ok(p) => Ok(Some(p)),
        Err(DecodeError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn decode_wave(bytes: &[u8]) -> Result<Clip> {
    let wave = Wave::parse(bytes)?;
    match wave.coding {
        Coding::Mpeg => decode(wave.data.to_vec(), "mp2"),
        Coding::Pcm16 => Ok(Clip {
            channels: wave.channels.into(),
            rate: wave.rate,
            samples: wave
                .data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&b| i16::from_le_bytes(b))
                .collect(),
        }),
    }
}

/// Tutto l'audio del gioco, indicizzato per nome.
pub struct Library {
    banks: Vec<Bank<File>>,
    names: HashMap<String, (usize, Vec<usize>)>,
    music: HashMap<String, PathBuf>,
    pub lines: Vec<Line>,
    /// Istanti notevoli delle musiche, in secondi.
    pub cues: HashMap<String, HashMap<String, f32>>,
}

fn walk(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        match entry.file_type() {
            Ok(t) if t.is_dir() => walk(&entry.path(), found),
            Ok(_) => found.push(entry.path()),
            Err(_) => {}
        }
    }
}

impl Library {
    /// `game` è la cartella del gioco installato. Quello che manca resta semplicemente muto.
    pub fn load(game: &Path) -> Self {
        let mut library = Self {
            banks: Vec::new(),
            names: HashMap::new(),
            music: HashMap::new(),
            lines: Vec::new(),
            cues: HashMap::new(),
        };
        let mut files = Vec::new();
        walk(game, &mut files);
        files.sort();
        for path in files {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let name = name.to_lowercase();
            let result = if let Some(name) = name.strip_suffix(".ogg") {
                library.music.insert(name.to_owned(), path.clone());
                Ok(())
            } else if let Some(name) = name.strip_suffix(".cue") {
                library.add_cues(name, &path)
            } else if name.ends_with(".lug") {
                library.add_bank(&path)
            } else if name == "bw2text.bin" && library.lines.is_empty() {
                library.add_text(&path)
            } else {
                Ok(())
            };
            if let Err(e) = result {
                eprintln!("{}: {e}", path.display());
            }
        }
        library
    }

    fn add_text(&mut self, path: &Path) -> Result<()> {
        self.lines = text::parse(&fs::read(path)?)?;
        Ok(())
    }

    /// Righe come `"siren1" = 7767`, in millesimi di secondo.
    fn add_cues(&mut self, music: &str, path: &Path) -> Result<()> {
        let text = String::from_utf8_lossy(&fs::read(path)?).to_lowercase();
        let cue = |line: &str| {
            let (name, time) = line.split_once('=')?;
            let seconds = time.trim().parse::<f32>().ok()? / 1000.0;
            Some((name.trim().trim_matches('"').to_owned(), seconds))
        };
        let cues = text.lines().filter_map(cue).collect();
        self.cues.insert(music.trim().to_owned(), cues);
        Ok(())
    }

    fn add_bank(&mut self, path: &Path) -> Result<()> {
        let mut bank = Bank::open(File::open(path)?)?;
        for (name, samples) in std::mem::take(&mut bank.names) {
            let place = (self.banks.len(), samples);
            self.names.entry(name).or_insert(place);
        }
        self.banks.push(bank);
        Ok(())
    }

    pub fn summary(&self) -> String {
        format!(
            "audio: {} musiche, {} suoni e voci, {} testi",
            self.music.len(),
            self.names.len(),
            self.lines.len()
        )
    }

    fn seconds(&self, name: &str) -> Option<f32> {
        let (bank, samples) = self.names.get(name)?;
        let all = samples.iter();
        let seconds = all.filter_map(|&i| Some(self.banks[*bank].samples[i]?.seconds));
        seconds.reduce(f32::max)
    }

    pub fn lengths(&self) -> HashMap<String, f32> {
        let names = self.names.keys();
        names
            .filter_map(|n| Some((n.clone(), self.seconds(n)?)))
            .collect()
    }

    /// Durata delle battute: quella della voce, oppure il tempo per leggerle.
    pub fn line_seconds(&self) -> Vec<f32> {
        let reading = |l: &Line| (l.text.chars().count() as f32 / 15.0).max(2.0);
        let seconds = |l: &Line| self.seconds(&l.name.to_lowercase());
        let lines = self.lines.iter();
        lines
            .map(|l| seconds(l).unwrap_or_else(|| reading(l)))
            .collect()
    }

    /// Decodifica ogni suono e ogni musica; restituisce quanti sono riusciti e gli errori.
    pub fn check(&mut self) -> (usize, Vec<String>) {
        let (mut good, mut bad) = (0, Vec::new());
        let mut note = |name: &str, clip: Result<Clip>| match clip {
            Ok(_) => good += 1,
            Err(e) => bad.push(format!("{name}: {e}")),
        };
        for (name, path) in &self.music {
            let bytes = fs::read(path).map_err(Into::into);
            note(name, bytes.and_then(|b| decode(b, "ogg")));
        }
        for (number, bank) in self.banks.iter_mut().enumerate() {
            for i in 0..bank.samples.len() {
                if let Some(s) = bank.samples[i] {
                    let bytes = bank.read(s).map_err(Into::into);
                    let clip = bytes.and_then(|b| decode_wave(&b));
                    note(&format!("banca {number}, suono {}", i + 1), clip);
                }
            }
        }
        (good, bad)
    }

    /// `pick` sceglie fra le varianti dello stesso suono.
    pub fn sound(&mut self, name: &str, pick: usize) -> Result<Clip> {
        let (bank, samples) = self.names.get(name).ok_or("suono assente")?;
        let bank = &mut self.banks[*bank];
        let sample = bank.samples[samples[pick % samples.len()]].ok_or("suono vuoto")?;
        decode_wave(&bank.read(sample)?)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Music,
    Speech,
    Effect,
}

struct Voice {
    kind: Kind,
    name: String,
    clip: Clip,
    at: f64,
    gain: f32,
    looped: bool,
    /// Quanto volume perde ogni secondo, se sta sfumando.
    fade: Option<f32>,
}

#[derive(Default)]
pub struct Mixer {
    voices: Vec<Voice>,
    /// Cambia a ogni musica chiesta: una decodifica finita tardi si riconosce da qui.
    turn: u64,
}

impl Mixer {
    /// Aggiunge a `out`, stereo alternato, i prossimi istanti.
    pub fn mix(&mut self, out: &mut [f32], rate: u32) {
        out.fill(0.0);
        for v in &mut self.voices {
            let c = &v.clip;
            let frames = c.samples.len() / c.channels;
            let step = f64::from(c.rate) / f64::from(rate);
            for pair in out.as_chunks_mut::<2>().0 {
                if v.at >= frames as f64 {
                    if !v.looped {
                        break;
                    }
                    v.at %= frames as f64;
                }
                let (i, k) = (v.at as usize, v.at.fract() as f32);
                let next = if i + 1 < frames { i + 1 } else { i };
                for (side, o) in pair.iter_mut().enumerate() {
                    let side = side.min(c.channels - 1);
                    let sample = |i: usize| f32::from(c.samples[i * c.channels + side]);
                    let value = sample(i) + (sample(next) - sample(i)) * k;
                    *o += value / 32768.0 * v.gain;
                }
                if let Some(fade) = v.fade {
                    v.gain = (v.gain - fade / rate as f32).max(0.0);
                }
                v.at += step;
            }
        }
        self.voices.retain(|v| {
            let frames = v.clip.samples.len() / v.clip.channels;
            (v.looped || v.at < frames as f64) && v.gain > 0.0
        });
        out.iter_mut().for_each(|o| *o = o.clamp(-1.0, 1.0));
    }

    fn start(&mut self, kind: Kind, name: String, clip: Clip, gain: f32, looped: bool) {
        self.voices.push(Voice {
            kind,
            name,
            clip,
            at: 0.0,
            gain,
            looped,
            fade: None,
        });
    }

    fn fade_music(&mut self, seconds: f32) {
        self.turn += 1;
        for v in self.voices.iter_mut().filter(|v| v.kind == Kind::Music) {
            v.fade = Some(v.gain / seconds.max(0.05));
        }
    }
}

pub struct Audio {
    library: Library,
    mixer: Arc<Mutex<Mixer>>,
    picks: usize,
    /// Le musiche sono lunghe: dal vivo si decodificano a parte, su file si aspettano.
    background: bool,
    _stream: Option<cpal::Stream>,
}

fn lock(mixer: &Mutex<Mixer>) -> MutexGuard<'_, Mixer> {
    mixer.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Audio {
    pub fn offline(library: Library) -> Self {
        Self {
            library,
            mixer: Arc::default(),
            picks: 0,
            background: false,
            _stream: None,
        }
    }

    /// Suona dalle casse del computer.
    pub fn live(library: Library) -> Result<Self> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or("nessuna uscita audio")?;
        let config = device.default_output_config()?;
        if config.sample_format() != cpal::SampleFormat::F32 {
            return Err(format!("uscita audio {} non gestita", config.sample_format()).into());
        }
        let config = config.config();
        let (channels, rate) = (usize::from(config.channels), config.sample_rate.0);
        let mut audio = Self::offline(library);
        audio.background = true;
        let mixer = audio.mixer.clone();
        let mut stereo = Vec::new();
        let stream = device.build_output_stream(
            &config,
            move |out: &mut [f32], _| {
                stereo.resize(out.len() / channels * 2, 0.0);
                lock(&mixer).mix(&mut stereo, rate);
                for (frame, pair) in out.chunks_mut(channels).zip(stereo.as_chunks::<2>().0) {
                    for (i, o) in frame.iter_mut().enumerate() {
                        *o = match (channels, i) {
                            (1, _) => (pair[0] + pair[1]) / 2.0,
                            (_, 0 | 1) => pair[i],
                            _ => 0.0,
                        };
                    }
                }
            },
            |e| eprintln!("audio: {e}"),
            None,
        )?;
        stream.play()?;
        audio._stream = Some(stream);
        Ok(audio)
    }

    pub fn mix(&self, out: &mut [f32], rate: u32) {
        lock(&self.mixer).mix(out, rate);
    }

    /// Zittisce tutto: si cambia isola.
    pub fn silence(&mut self) {
        let mut mixer = lock(&self.mixer);
        mixer.fade_music(1.0);
        mixer.voices.retain(|v| v.kind == Kind::Music);
    }

    pub fn play(&mut self, sound: Sound) {
        self.picks += 1;
        if let Err((name, e)) = self.try_play(sound) {
            eprintln!("audio: {name}: {e}");
        }
    }

    fn try_play(&mut self, sound: Sound) -> std::result::Result<(), (String, String)> {
        match sound {
            Sound::Music { name, looped } => {
                let missing = || (name.clone(), "musica assente".into());
                let path = self
                    .library
                    .music
                    .get(name.trim())
                    .or(self.library.music.get(&name));
                let path = path.ok_or_else(missing)?.clone();
                let turn = {
                    let mut mixer = lock(&self.mixer);
                    mixer.fade_music(1.0);
                    mixer.turn
                };
                let mixer = self.mixer.clone();
                let work = move || {
                    let clip = fs::read(&path)
                        .map_err(Into::into)
                        .and_then(|b| decode(b, "ogg"));
                    let clip = clip.map_err(|e| (name.clone(), e.to_string()))?;
                    let mut mixer = lock(&mixer);
                    if mixer.turn == turn {
                        mixer.start(Kind::Music, name, clip, MUSIC_GAIN, looped);
                    }
                    Ok(())
                };
                if !self.background {
                    return work();
                }
                std::thread::spawn(move || {
                    if let Err((name, e)) = work() {
                        eprintln!("audio: {name}: {e}");
                    }
                });
            }
            Sound::StopMusic { fade } => lock(&self.mixer).fade_music(fade),
            Sound::Speech { line } => {
                let Some(line) = self.library.lines.get(line) else {
                    return Ok(());
                };
                println!("{}: {}", line.speaker, spoken(&line.text));
                let name = line.name.to_lowercase();
                // Alcune battute sono solo scritte.
                if self.library.names.contains_key(&name) {
                    self.start(Kind::Speech, name, (1.0, 1.0), false)?;
                }
            }
            Sound::StopSpeech => lock(&self.mixer).voices.retain(|v| v.kind != Kind::Speech),
            Sound::Effect {
                name,
                distance,
                looped,
                pitch,
            } => {
                let gain = EFFECT_GAIN / (1.0 + (distance / HALF_DISTANCE).powi(2));
                self.start(Kind::Effect, name, (gain, pitch), looped)?;
            }
            Sound::StopEffect { name } => lock(&self.mixer)
                .voices
                .retain(|v| v.kind != Kind::Effect || v.name != name),
        }
        Ok(())
    }

    fn start(
        &mut self,
        kind: Kind,
        name: String,
        (gain, pitch): (f32, f32),
        looped: bool,
    ) -> std::result::Result<(), (String, String)> {
        match self.library.sound(&name, self.picks) {
            Ok(mut clip) => {
                clip.rate = (clip.rate as f32 * pitch.clamp(0.1, 8.0)) as u32;
                lock(&self.mixer).start(kind, name, clip, gain, looped);
                Ok(())
            }
            Err(e) => Err((name, e.to_string())),
        }
    }
}

/// Scrive un WAV stereo a 16 bit.
pub fn write_wav(path: &str, rate: u32, samples: &[f32]) -> Result<()> {
    let size = u32::try_from(samples.len() * 2)?;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 2, 0]);
    out.extend(rate.to_le_bytes());
    out.extend((rate * 4).to_le_bytes());
    out.extend([4, 0, 16, 0]);
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    for s in samples {
        out.extend(((s * 32767.0) as i16).to_le_bytes());
    }
    Ok(fs::write(path, out)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(rate: u32, value: i16, frames: usize) -> Clip {
        Clip {
            channels: 1,
            rate,
            samples: vec![value; frames],
        }
    }

    #[test]
    fn mixer_resamples_loops_fades_and_drops_finished_voices() {
        let mut m = Mixer::default();
        // 10 campioni a metà frequenza durano 20 campioni in uscita.
        m.start(Kind::Effect, "a".into(), clip(500, 16384, 10), 1.0, false);
        let mut out = [0.0; 60];
        m.mix(&mut out, 1000);
        assert_eq!((out[0], out[1], out[38], out[40]), (0.5, 0.5, 0.5, 0.0));
        assert!(m.voices.is_empty());

        m.start(Kind::Music, "b".into(), clip(1000, 16384, 7), 1.0, true);
        m.mix(&mut out, 1000);
        assert!(out.iter().all(|&o| o == 0.5));
        m.fade_music(0.05);
        let mut long = [0.0; 200];
        m.mix(&mut long, 1000);
        assert!(long[0] > long[40] && long[40] > 0.0 && long[150] == 0.0);
        assert!(m.voices.is_empty());
    }
}
