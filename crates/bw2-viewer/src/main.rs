mod actors;
mod audio;
mod body;
mod camera;
mod cast;
mod effects;
mod ground;
mod hand;
mod mesh;
mod objects;
mod play;
mod render;
mod scene;
mod solids;
mod sprites;
mod subtitle;
mod texture;
mod window;

use audio::{Audio, Library};
use bw2_formats::terrain::Terrain;
use camera::Camera;
use render::{Extras, Renderer};
use scene::Scene;
use std::{error::Error, fs, path::Path, process::ExitCode, time::Instant};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Chiede le texture compresse solo se la GPU le offre.
fn device_descriptor(adapter: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
    wgpu::DeviceDescriptor {
        required_features: adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC,
        ..Default::default()
    }
}

fn screenshot(scene: Scene, frame: (Camera, Extras), output: &str) -> Result<()> {
    screenshot_without(scene, frame, &[], output)
}

/// Immagine dell'isola senza gli oggetti presi dalla mano.
fn screenshot_without(
    scene: Scene,
    frame: (Camera, Extras),
    taken: &[hand::Taken],
    output: &str,
) -> Result<()> {
    const W: u32 = 1600;
    const H: u32 = 900;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .ok_or("nessuna GPU disponibile")?;
    let info = adapter.get_info();
    let (device, queue) =
        pollster::block_on(adapter.request_device(&device_descriptor(&adapter), None))?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let mut renderer = Renderer::new(&device, &queue, format, scene);
    for (model, instance) in taken {
        renderer.take(model, instance);
    }
    let view = texture.create_view(&Default::default());
    let (mut visible, start) = ((0, 0), Instant::now());
    const FRAMES: u32 = 100;
    for _ in 0..FRAMES {
        let mut encoder = device.create_command_encoder(&Default::default());
        visible = renderer.draw(
            &device,
            &queue,
            &mut encoder,
            &view,
            (W, H),
            (&frame.0, &frame.1),
        );
        queue.submit([encoder.finish()]);
        device.poll(wgpu::Maintain::Wait);
    }
    println!(
        "{} ({:?}): {:.2} ms a fotogramma, {}/{} blocchi e {} oggetti visibili, {} rettangoli di effetti",
        info.name,
        info.backend,
        start.elapsed().as_secs_f64() * 1000.0 / f64::from(FRAMES),
        visible.0,
        renderer.chunk_count(),
        visible.1,
        frame.1.sprites.len()
    );
    let stride = W * 4; // 6400, già multiplo di 256
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(stride * H),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::Maintain::Wait);
    rx.recv()??;
    let mut png = png::Encoder::new(fs::File::create(output)?, W, H);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()?
        .write_image_data(&buffer.slice(..).get_mapped_range())?;
    Ok(())
}

fn library(terrain: &str) -> Library {
    // I terreni sono in Data/landscape/BW2, dentro la cartella del gioco.
    let game = Path::new(terrain).ancestors().nth(4);
    let library = Library::load(
        game.filter(|g| !g.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    );
    println!("{}", library.summary());
    library
}

/// Prende l'oggetto più vicino a un punto, lo solleva, lo lancia verso destra e fotografa.
fn try_hand(scene: Scene, (x, z): (f32, f32), seconds: f32, output: &str) -> Result<()> {
    const DT: f32 = 1.0 / 60.0;
    let mut hand = hand::Hand::new(&scene.batches);
    let at = hand.nearest(x, z).ok_or("niente da afferrare")?;
    let eye = at + glam::Vec3::new(0.0, 14.0, 24.0);
    let camera = Camera::from_map([eye.x, eye.y, eye.z, at.x + 6.0, at.y, at.z]);
    let ground = scene.ground.clone();
    let solids = solids::Solids::new(&scene.batches, hand::movable);
    let land = body::Land {
        solids: &solids,
        height: &|x, z| ground.elevation_at(x, z),
        water: scene.terrain.water,
    };
    let mut extras = Extras::default();
    let mut step = |hand: &mut hand::Hand, to: glam::Vec3| {
        extras.figures.clear();
        let ray = Some((eye, (to - eye).normalize()));
        hand.advance(DT, ray, &land, &mut extras.figures, None, &|_| None);
    };
    // Un secondo per arrivare e uno per sollevare, poi un colpo di mano di un quarto di secondo.
    let frames = (seconds * 60.0) as u32;
    for i in 0..frames.max(1) {
        if i == 60 && !hand.grab(&[], None, &|_| None) {
            return Err("presa mancata".into());
        }
        let sweep = (i.saturating_sub(120) as f32 / 15.0).min(1.0);
        step(&mut hand, at + glam::Vec3::X * sweep * 6.0);
        if i == 134 {
            hand.release(&land);
        }
    }
    for f in &extras.figures {
        println!(
            "{} in {:.1?}, rotazione {:.2?}",
            f.model, f.position, f.tilt
        );
    }
    let taken = std::mem::take(&mut hand.taken);
    screenshot_without(scene, (camera, extras), &taken, output)
}

/// Mostra effetti visivi in fila, a dieci unità l'uno dall'altro.
fn show_effects(
    scene: Scene,
    names: &str,
    (x, z): (f32, f32),
    seconds: f32,
    output: &str,
) -> Result<()> {
    const STEP: f32 = 10.0;
    let effects = scene.effects.clone().ok_or("effetti visivi assenti")?;
    let mut theatre = effects::Theatre::new(effects);
    let names: Vec<&str> = names.split(',').collect();
    let row = (names.len() - 1) as f32 * STEP;
    let place = |(i, name): (usize, &&str)| {
        let x = x + i as f32 * STEP - row / 2.0;
        let y = scene.ground.elevation_at(x, z);
        (i as u32, bw2_world::Thing::effect(name, [x, y, z], 1.0))
    };
    let things = names.iter().enumerate().map(place).collect();
    (0..(seconds * 60.0) as u32).for_each(|_| theatre.advance(1.0 / 60.0, &things));
    let sprites = theatre.sprites();
    println!("{} rettangoli", sprites.len());
    let (y, back) = (scene.ground.elevation_at(x, z), row * 0.6 + 14.0);
    let camera = Camera::from_map([x, y + back * 0.4, z + back, x, y + 2.0, z]);
    let extras = Extras {
        sprites,
        ..Default::default()
    };
    screenshot(scene, (camera, extras), output)
}

/// Scrive su file quello che si sentirebbe nella scena.
fn record(mut show: play::Show, library: Library, steps: u32, output: &str) -> Result<()> {
    const RATE: u32 = 44_100;
    let mut audio = Audio::offline(library);
    let mut all = Vec::new();
    let mut step = [0.0; RATE as usize / 60 * 2];
    for _ in 0..steps {
        show.advance(1.0 / 60.0)?;
        show.sounds().into_iter().for_each(|s| audio.play(s));
        audio.mix(&mut step, RATE);
        all.extend(step);
    }
    show.report();
    audio::write_wav(output, RATE, &all)
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [file] => {
            let mut scene = Scene::load(file)?;
            // Senza archivio resta il solo terreno.
            if !scene.batches.is_empty() {
                scene = scene.with_actors(file)?;
            }
            window::run(scene, None)
        }
        [file, "--hand", x, z, seconds, output] => {
            let scene = Scene::load(file)?.with_actors(file)?;
            try_hand(scene, (x.parse()?, z.parse()?), seconds.parse()?, output)
        }
        [file, "--play", script_file, script] => {
            let scene = Scene::load(file)?.with_actors(file)?;
            let library = library(file);
            let show = play::Show::new(script_file, script, &scene, &library)?;
            // Senza casse la scena si guarda lo stesso.
            let audio = Audio::live(library);
            let audio = audio.map_err(|e| eprintln!("audio: {e}")).ok();
            window::run(scene, Some((show, audio)))
        }
        [file, "--play", script_file, script, seconds, output] => {
            let scene = Scene::load(file)?.with_actors(file)?;
            let library = library(file);
            let mut show = play::Show::new(script_file, script, &scene, &library)?;
            let steps = (seconds.parse::<f32>()? * 60.0) as u32;
            if output.ends_with(".wav") {
                return record(show, library, steps, output);
            }
            (0..steps).try_for_each(|_| show.advance(1.0 / 60.0))?;
            show.report();
            screenshot(scene, show.frame(), output)
        }
        [file, "--check-audio"] => {
            let (good, bad) = library(file).check();
            bad.iter().for_each(|e| eprintln!("{e}"));
            println!("{good} suoni decodificati, {} errori", bad.len());
            Ok(())
        }
        [file, mode @ ("--screenshot" | "--screenshot-start"), output] => {
            let scene = Scene::load(file)?;
            let camera = match scene.camera {
                Some(c) if mode == "--screenshot-start" => Camera::from_map(c),
                _ => Camera::overview(scene.terrain.size),
            };
            screenshot(scene, (camera, Extras::default()), output)
        }
        [file, "--screenshot-at", x, z, output] => {
            let (x, z): (f32, f32) = (x.parse()?, z.parse()?);
            let ground = Terrain::parse(&fs::read(file)?)?.elevation_at(x, z);
            let camera = Camera::from_map([x - 55.0, ground + 50.0, z - 55.0, x, ground, z]);
            screenshot(Scene::load(file)?, (camera, Extras::default()), output)
        }
        [file, "--effects", names, x, z, seconds, output] => {
            let scene = Scene::load(file)?.with_actors(file)?;
            let (x, z): (f32, f32) = (x.parse()?, z.parse()?);
            show_effects(scene, names, (x, z), seconds.parse()?, output)
        }
        _ => Err("uso:
  bw2-viewer FILE.ter
  bw2-viewer FILE.ter --play FILE.chl SCRIPT [SECONDI USCITA.png|USCITA.wav]
  bw2-viewer FILE.ter --effects EFFETTO.ves,... X Z SECONDI USCITA.png
  bw2-viewer FILE.ter --hand X Z SECONDI USCITA.png
  bw2-viewer FILE.ter --check-audio
  bw2-viewer FILE.ter --screenshot | --screenshot-start | --screenshot-at X Z  USCITA.png"
            .into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("errore: {e}");
            ExitCode::FAILURE
        }
    }
}
