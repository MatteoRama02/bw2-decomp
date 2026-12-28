mod camera;
mod mesh;
mod render;
mod window;

use camera::Camera;
use mesh::Mesh;
use render::Renderer;
use std::{error::Error, fs, process::ExitCode, time::Instant};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn load(path: &str) -> Result<Mesh> {
    let start = Instant::now();
    let mesh = Mesh::new(&bw2_formats::terrain::Terrain::parse(&fs::read(path)?)?);
    println!(
        "caricato in {:.0?}: {} vertici, {} triangoli",
        start.elapsed(),
        mesh.vertices.len(),
        mesh.indices.len() / 3
    );
    Ok(mesh)
}

fn screenshot(mesh: Mesh, camera: Camera, output: &str) -> Result<()> {
    const W: u32 = 1600;
    const H: u32 = 900;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .ok_or("nessuna GPU disponibile")?;
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default(), None))?;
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
    let mut renderer = Renderer::new(&device, format, mesh);
    let view = texture.create_view(&Default::default());
    let (mut visible, start) = (0, Instant::now());
    const FRAMES: u32 = 100;
    for _ in 0..FRAMES {
        let mut encoder = device.create_command_encoder(&Default::default());
        visible = renderer.draw(&device, &queue, &mut encoder, &view, (W, H), &camera);
        queue.submit([encoder.finish()]);
        device.poll(wgpu::Maintain::Wait);
    }
    println!(
        "{} ({:?}): {:.2} ms a fotogramma, {visible}/{} blocchi visibili",
        info.name,
        info.backend,
        start.elapsed().as_secs_f64() * 1000.0 / f64::from(FRAMES),
        renderer.chunk_count()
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
        [file] => window::run(load(file)?),
        [file, "--screenshot", output] => {
            let mesh = load(file)?;
            let camera = Camera::overview(mesh.size);
            screenshot(mesh, camera, output)
        }
        _ => Err("uso: bw2-viewer FILE.ter [--screenshot USCITA.png]".into()),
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
