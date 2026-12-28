mod actors;
mod camera;
mod cast;
mod ground;
mod mesh;
mod objects;
mod play;
mod render;
mod scene;
mod texture;
mod window;

use bw2_formats::terrain::Terrain;
use camera::Camera;
use render::{Extras, Renderer};
use scene::Scene;
use std::{error::Error, fs, process::ExitCode, time::Instant};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Chiede le texture compresse solo se la GPU le offre.
fn device_descriptor(adapter: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
    wgpu::DeviceDescriptor {
        required_features: adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC,
        ..Default::default()
    }
}

fn screenshot(scene: Scene, frame: (Camera, Extras), output: &str) -> Result<()> {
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
        "{} ({:?}): {:.2} ms a fotogramma, {}/{} blocchi e {} oggetti visibili",
        info.name,
        info.backend,
        start.elapsed().as_secs_f64() * 1000.0 / f64::from(FRAMES),
        visible.0,
        renderer.chunk_count(),
        visible.1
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

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [file] => window::run(Scene::load(file)?, None),
        [file, "--play", script_file, script] => {
            let scene = Scene::load(file)?.with_actors(file)?;
            let show = play::Show::new(script_file, script, &scene)?;
            window::run(scene, Some(show))
        }
        [file, "--play", script_file, script, seconds, output] => {
            let scene = Scene::load(file)?.with_actors(file)?;
            let mut show = play::Show::new(script_file, script, &scene)?;
            let steps = (seconds.parse::<f32>()? * 60.0) as u32;
            (0..steps).try_for_each(|_| show.advance(1.0 / 60.0))?;
            show.report();
            screenshot(scene, show.frame(), output)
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
        _ => Err("uso:
  bw2-viewer FILE.ter
  bw2-viewer FILE.ter --play FILE.chl SCRIPT [SECONDI USCITA.png]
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
