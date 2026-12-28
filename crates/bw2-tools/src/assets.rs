use bw2_formats::{anim::Library, archive::Archive, model::Model, terrain::Terrain};
use std::{error::Error, fs, fs::File, io::BufWriter, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn list(path: &str) -> Result<()> {
    for e in Archive::open(File::open(path)?)?.entries {
        println!("{:>10} {}", e.size, e.name);
    }
    Ok(())
}

pub fn extract(path: &str, filter: &str, output: &str) -> Result<()> {
    let mut archive = Archive::open(File::open(path)?)?;
    let filter = filter.to_lowercase();
    let mut count = 0;
    for e in archive.entries.clone() {
        if !e.name.to_lowercase().contains(&filter) {
            continue;
        }
        let relative = e
            .safe_path()
            .ok_or_else(|| format!("percorso non sicuro: {}", e.name))?;
        let target = Path::new(output).join(relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(target, archive.read(&e)?)?;
        count += 1;
    }
    println!("{count} file estratti");
    Ok(())
}

/// Sinistra: quote ombreggiate. Destra: colori dei livelli mescolati per peso.
pub fn terrain(input: &str, output: &str) -> Result<()> {
    let t = Terrain::parse(&fs::read(input)?)?;
    let max = f32::from(t.heights.iter().copied().max().unwrap_or(1).max(1));
    println!(
        "{}x{} cella={} scala={} mare={} quota max={}",
        t.width,
        t.height,
        t.cell_size,
        t.height_scale,
        t.sea_level,
        max * t.height_scale
    );
    let mut pixels = vec![0u8; t.width * t.height * 6];
    for y in 0..t.height {
        for x in 0..t.width {
            let i = y * t.width + x;
            let slope = t.elevation((x + 1).min(t.width - 1), y) - t.elevation(x, y);
            let level = f32::from(t.heights[i]) / max;
            let grey = ((level.sqrt() * 200.0) + slope * 12.0).clamp(0.0, 255.0) as u8;
            let c = t.colour(x, y);
            let row = y * t.width * 2;
            pixels[(row + x) * 3..][..3].fill(grey);
            pixels[(row + t.width + x) * 3..][..3].copy_from_slice(&c);
        }
    }
    for (n, l) in t.layers.iter().enumerate() {
        let mean = l.weight.iter().map(|&w| u64::from(w)).sum::<u64>() / l.weight.len() as u64;
        println!("livello {n}: peso medio {mean} {}", l.texture);
    }
    let mut enc = png::Encoder::new(
        BufWriter::new(File::create(output)?),
        t.width as u32 * 2,
        t.height as u32,
    );
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&pixels)?;
    Ok(())
}

/// Un riepilogo per file; gli errori non fermano gli altri.
pub fn models(paths: &[&str]) -> Result<()> {
    let mut failed = 0;
    for path in paths {
        match fs::read(path)
            .map_err(Into::into)
            .and_then(|b| Model::parse(&b))
        {
            Ok(m) => {
                let meshes: Vec<String> = m
                    .meshes
                    .iter()
                    .map(|x| format!("{}[gruppo {}, {} parti]", x.name, x.group, x.parts.len()))
                    .collect();
                println!(
                    "OK {path}: {} vertici, {} triangoli, {}",
                    m.vertices.len(),
                    m.indices.len() / 3,
                    meshes.join(" ")
                );
            }
            Err(e) => {
                failed += 1;
                println!("NO {path}: {e}");
            }
        }
    }
    println!("{} letti, {failed} non letti", paths.len() - failed);
    Ok(())
}

pub fn animations(paths: &[&str]) -> Result<()> {
    for path in paths {
        let l = Library::parse(&fs::read(path)?).map_err(|e| format!("{path}: {e}"))?;
        println!(
            "{path}: {} ossa, {} animazioni",
            l.bones.len(),
            l.clips.len()
        );
        for c in &l.clips {
            let kind = if c.cyclic { "ciclo" } else { "singola" };
            println!(
                "  {} {:.1} s, {kind}, {:.2} di strada",
                c.name,
                c.seconds(),
                c.distance
            );
        }
    }
    Ok(())
}
