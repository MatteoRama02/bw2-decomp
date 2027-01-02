// Con un doppio clic su Windows non si apre il terminale.
#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]

mod actors;
mod audio;
mod body;
mod camera;
mod cast;
mod effects;
mod ground;
mod hand;
mod journey;
mod launcher;
mod mesh;
mod objects;
mod panel;
mod play;
mod render;
mod scene;
mod sky;
mod solids;
mod sprites;
mod stage;
mod steer;
mod subtitle;
mod texture;
mod toolbar;
mod window;

use audio::{Audio, Library};
use bw2_formats::terrain::Terrain;
use bw2_world::{toolbar::Button, Baggage, Thing};
use camera::Camera;
use journey::Island;
use render::{Extras, Renderer};
use scene::Scene;
use std::{error::Error, fs, path::Path, process::ExitCode, time::Instant};
use winit::event_loop::EventLoop;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Chiede le texture compresse solo se la GPU le offre.
fn device_descriptor(adapter: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
    wgpu::DeviceDescriptor {
        required_features: adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC,
        ..Default::default()
    }
}

fn screenshot(scene: Scene, frame: (Camera, Extras), output: &str) -> Result<()> {
    Stage::new(scene)?.save(&frame, output)
}

const W: u32 = 1600;
const H: u32 = 900;

/// Disegna senza finestra.
struct Stage {
    info: wgpu::AdapterInfo,
    device: wgpu::Device,
    queue: wgpu::Queue,
    texture: wgpu::Texture,
    renderer: Renderer,
}

impl Stage {
    fn new(scene: Scene) -> Result<Self> {
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .ok_or("nessuna GPU disponibile")?;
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
        let renderer = Renderer::new(&device, &queue, format, scene);
        Ok(Self {
            info: adapter.get_info(),
            device,
            queue,
            texture,
            renderer,
        })
    }

    /// Blocchi di terreno e oggetti visibili.
    fn draw(&mut self, frame: &(Camera, Extras)) -> (usize, usize) {
        let view = self.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let visible = self.renderer.draw(
            &self.device,
            &self.queue,
            &mut encoder,
            &view,
            (W, H),
            (&frame.0, &frame.1),
        );
        self.queue.submit([encoder.finish()]);
        self.device.poll(wgpu::Maintain::Wait);
        visible
    }

    fn save(&mut self, frame: &(Camera, Extras), output: &str) -> Result<()> {
        const FRAMES: u32 = 100;
        let (mut visible, start) = ((0, 0), Instant::now());
        for _ in 0..FRAMES {
            visible = self.draw(frame);
        }
        println!(
            "{} ({:?}): {:.2} ms a fotogramma, {}/{} blocchi e {} oggetti visibili, {} rettangoli di effetti",
            self.info.name,
            self.info.backend,
            start.elapsed().as_secs_f64() * 1000.0 / f64::from(FRAMES),
            visible.0,
            self.renderer.chunk_count(),
            visible.1,
            frame.1.sprites.len()
        );
        let stride = W * 4; // 6400, già multiplo di 256
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(stride * H),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            self.texture.size(),
        );
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()??;
        let mut png = png::Encoder::new(fs::File::create(output)?, W, H);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.write_header()?
            .write_image_data(&buffer.slice(..).get_mapped_range())?;
        Ok(())
    }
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
    let mut stage = Stage::new(scene)?;
    for (model, instance) in &hand.taken {
        stage.renderer.take(model, instance);
    }
    stage.save(&(camera, extras), output)
}

/// Una mossa di prova: istante, punto in cui premere e punto in cui lasciare.
#[derive(Clone)]
struct Move {
    at: f32,
    from: [f32; 2],
    to: [f32; 2],
    /// Cerca la persona più vicina al punto di partenza.
    seek: bool,
    /// `~~`: solo fra gli adulti liberi della propria città.
    idle: bool,
    /// `^`: parte dalla bandiera o pergamena più vicina.
    flag: bool,
    /// `^#3`: parte dalla bandiera del quarto plotone di chi gioca, ovunque sia.
    squad: Option<usize>,
    /// Lascia ciò che ha preso accanto a una persona dell'altro sesso.
    meet: bool,
    /// Lascia mentre la mano si muove ancora.
    throw: bool,
    /// Comando della telecamera, invece di prendere qualcosa.
    steer: Option<Gesture>,
    /// Istanti in cui premere e lasciare.
    clicks: Vec<[f32; 2]>,
    /// Preme un pulsante della Barra strumenti o un tasto funzione.
    button: Option<Push>,
    /// Punta alla creatura di chi gioca, muovendo la mano a tanti radianti al secondo.
    pet: Option<f32>,
}

#[derive(Clone, Copy)]
enum Push {
    Button(Button),
    Key(usize),
    /// Scrive a che punto è la partita.
    Report,
}

/// `#barra`, `#compra`, `#avanti`, `#indietro`, `#tab3`, `#voce10`, `#f4` o `#stato`.
fn push(name: &str) -> Result<Push> {
    let number = |prefix: &str| name.strip_prefix(prefix)?.parse::<u32>().ok();
    if name == "stato" {
        return Ok(Push::Report);
    }
    Ok(Push::Button(match name {
        "barra" => Button::Opener,
        "compra" => Button::Buy,
        "avanti" => Button::Forward,
        "indietro" => Button::Back,
        _ => match (number("tab"), number("voce"), number("f")) {
            (Some(i), ..) => Button::Tab(i as usize),
            (_, Some(a), _) => Button::Item(a),
            (.., Some(key @ 1..=6)) => return Ok(Push::Key(key as usize - 1)),
            _ => return Err(format!("pulsante {name} sconosciuto").into()),
        },
    }))
}

/// Mezzo secondo per arrivare, uno e mezzo per spostarsi, mezzo da fermi.
const PRESS: f32 = 0.5;
const CARRY: f32 = 1.5;
const RELEASE: f32 = 2.5;
/// Chi lancia dà un colpo più rapido.
const FLICK: f32 = 0.6;

/// Quanti punti trascinare (o scatti di rotellina), e in quanti secondi.
#[derive(Clone, Copy)]
struct Gesture {
    kind: char,
    by: [f32; 2],
    seconds: f32,
    /// Il punto di partenza è sullo schermo, da -1 a 1, e non sull'isola.
    screen: bool,
}

/// Mosse separate da spazi: `12:968,1508` è un clic, `40:967,1521>940,1540` prende e porta,
/// `40:~967,1521>~0,0` lascia chi è più vicino accanto a qualcuno dell'altro sesso;
/// `40:967,1521>>940,1540` prende e lancia, `40:~967,1521>940,1540` prende chi è più vicino,
/// `40:~~967,1521>940,1540` l'adulto senza lavoro più vicino,
/// `40:^#3` prende la bandiera del quarto plotone di chi gioca.
/// La telecamera si muove premendo su un punto e trascinando di tanti punti dello schermo:
/// `40:p967,1521>-300,0/2` sposta il terreno per due secondi, `r` gira attorno, `z` usa la
/// rotellina per il primo dei due numeri, `s` trascina il cielo. Con `@` il punto è sullo schermo, da -1 a 1.
/// `40:d967,1521` è un doppio clic, `40:m` un clic sulla propria creatura e `40:m0.3/2` la
/// strofina per due secondi a 0,3 radianti al secondo: piano è una carezza, forte uno schiaffo.
/// `40:#tab3` preme sulla Barra strumenti, `40:#stato` scrive a che punto è la partita.
fn moves(text: &str) -> Result<Vec<Move>> {
    let point = |t: &str| -> Result<[f32; 2]> {
        let (x, z) = t.split_once(',').ok_or("punto senza virgola")?;
        Ok([x.parse()?, z.parse()?])
    };
    let one = |t: &str| {
        let (at, path) = t.split_once(':').ok_or("mossa senza istante")?;
        const TAP: [f32; 2] = [PRESS, PRESS + 0.1];
        let plain = Move {
            at: at.parse()?,
            from: [0.0; 2],
            to: [0.0; 2],
            seek: false,
            idle: false,
            flag: false,
            squad: None,
            meet: false,
            throw: false,
            steer: None,
            clicks: vec![TAP],
            button: None,
            pet: None,
        };
        if let Some(name) = path.strip_prefix('#') {
            return Ok(Move {
                button: Some(push(name)?),
                clicks: Vec::new(),
                ..plain
            });
        }
        if let Some(rest) = path.strip_prefix('m') {
            let (speed, seconds) = rest.split_once('/').unwrap_or(("0", "0.1"));
            return Ok(Move {
                pet: Some(speed.parse()?),
                clicks: vec![[PRESS, PRESS + seconds.parse::<f32>()?]],
                ..plain
            });
        }
        if let Some(at) = path.strip_prefix('d') {
            let from = point(at)?;
            return Ok(Move {
                from,
                to: from,
                clicks: vec![TAP, TAP.map(|t| t + 0.25)],
                ..plain
            });
        }
        if let Some(kind) = path.chars().next().filter(|c| "przs".contains(*c)) {
            let (from, rest) = path[1..].split_once('>').ok_or("gesto senza misura")?;
            let (by, seconds) = rest.split_once('/').unwrap_or((rest, "1.5"));
            let steer = Gesture {
                kind,
                by: point(by)?,
                seconds: seconds.parse()?,
                screen: from.starts_with('@'),
            };
            let from = from.trim_start_matches('@');
            // Il cielo si tiene con la mano, il resto è della telecamera.
            let clicks = match kind {
                's' => vec![[PRESS, PRESS + steer.seconds]],
                _ => Vec::new(),
            };
            return Ok(Move {
                from: point(from)?,
                to: point(from)?,
                steer: Some(steer),
                clicks,
                ..plain
            });
        }
        let (from, to) = path.split_once('>').unwrap_or((path, path));
        let throw = to.starts_with('>');
        let squad = from.strip_prefix("^#").map(str::parse).transpose()?;
        Ok(Move {
            from: match squad {
                Some(_) => [0.0; 2],
                None => point(from.trim_start_matches(['~', '^']))?,
            },
            squad,
            seek: from.starts_with(['~', '^']),
            idle: from.starts_with("~~"),
            flag: from.starts_with('^'),
            meet: path.contains(">~"),
            to: match squad {
                Some(_) if from == to => [0.0; 2],
                _ => point(to.trim_start_matches(['>', '~', '^']))?,
            },
            throw,
            clicks: vec![[PRESS, if throw { PRESS + FLICK } else { RELEASE }]],
            ..plain
        })
    };
    text.split_whitespace().map(one).collect()
}

/// Gioca una scena senza finestra, con le mosse date, e fotografa la fine. Se gli script
/// chiedono un'altra isola si ferma lì, e dice quando e quale.
fn rehearse(
    scene: Scene,
    show: &mut play::Show,
    moves: &[Move],
    time: std::ops::Range<f32>,
    output: &str,
) -> Result<Option<(f32, String)>> {
    const DT: f32 = 1.0 / 60.0;
    const ASPECT: f32 = 16.0 / 9.0;
    let ground = scene.ground.clone();
    let solids = solids::Solids::new(&scene.batches, hand::movable);
    let mut hand = hand::Hand::new(&scene.batches);
    let land = body::Land {
        height: &|x, z| ground.elevation_at(x, z),
        water: scene.terrain.water,
        solids: &solids,
    };
    let spot = |[x, z]: [f32; 2]| glam::Vec3::new(x, ground.elevation_at(x, z) + 0.5, z);
    let first = moves.iter().find(|m| m.button.is_none());
    let first = first.ok_or("nessuna mossa sull'isola")?;
    let watch = |m: &Move| {
        let at = spot(m.from);
        let eye = at + glam::Vec3::new(0.0, 30.0, 30.0);
        Camera::from_map([eye.x, eye.y, eye.z, at.x, at.y, at.z])
    };
    // Con i comandi della telecamera si guarda da dove essa si trova, come nella finestra.
    let steers = moves.iter().any(|m| m.steer.is_some());
    let mut owners = std::collections::HashMap::new();
    let mut steer = steer::Steer::default();
    let mut free = watch(first);
    if let (true, Some(c)) = (steers, scene.camera) {
        free = Camera::from_map(c);
    }
    let mut stage = Stage::new(scene)?;
    let mut frame = (free, Extras::default());
    let (mut said, mut listed) = (None, None);
    let (mut chosen, mut refused) = (None, Vec::new());
    let mut found = [0.0; 2];
    let mut lift = 0.0;
    let mut partner = None;
    let mut start = [0.0; 2];
    for i in (time.start / DT) as u32..(time.end / DT) as u32 {
        let now = i as f32 * DT;
        let filmed = show.holds_camera();
        let turn = moves.iter().rfind(|m| m.at <= now && m.button.is_none());
        let mut turn = turn.unwrap_or(first).clone();
        if turn.seek {
            if now < turn.at + PRESS {
                let far = |p: [f32; 3]| (p[0] - turn.from[0]).hypot(p[2] - turn.from[1]);
                let world = &*show.world();
                let people = world.things().values();
                let people = people.filter(|t| match turn.flag {
                    true => t.is_flag() || t.is_scroll(),
                    false => t.pickable() == Some(bw2_world::Pick::Person),
                });
                let idle = world.idle_hands();
                let near = match turn.squad {
                    Some(i) => {
                        let flag = world.banners().nth(i);
                        flag.and_then(|id| world.things().get(&id))
                    }
                    None if turn.idle => {
                        let idle = idle.filter(|(id, _)| !refused.contains(id));
                        let far = |t: &(u32, &bw2_world::Thing)| far(t.1.position);
                        let near = idle.min_by(|a, b| far(a).total_cmp(&far(b)));
                        chosen = near.map(|(id, _)| id);
                        near.map(|(_, t)| t)
                    }
                    None => people.min_by(|a, b| far(a.position).total_cmp(&far(b.position))),
                };
                // Stanno anche in cima alle torri, sopra i soldati o sospese in aria.
                lift = near.filter(|_| turn.flag).map_or(0.0, |t| {
                    let [x, y, z] = t.position;
                    y + 1.0 - ground.elevation_at(x, z)
                });
                found = near.map_or(turn.from, |t| [t.position[0], t.position[2]]);
            }
            if turn.to == turn.from {
                turn.to = found;
            }
            turn.from = found;
        }
        if turn.meet {
            let world = show.world();
            let held = world.hand.held.and_then(|id| world.things().get(&id));
            if let Some(me) = held {
                let far = |t: &Thing| {
                    let [x, _, z] = t.position;
                    (x - turn.from[0]).hypot(z - turn.from[1])
                };
                let people = world.things().values().filter(|t| {
                    t.pickable() == Some(bw2_world::Pick::Person) && t.is_male() != me.is_male()
                });
                let near = people.min_by(|a, b| far(a).total_cmp(&far(b)));
                partner = near.map(|t| [t.position[0], t.position[2]]);
            }
            turn.to = partner.unwrap_or(turn.to);
        }
        let pet = turn.pet.and_then(|_| {
            let world = show.world();
            world.things().get(&world.pet()?).map(|t| t.position)
        });
        if let Some([x, _, z]) = pet {
            (turn.from, turn.to) = ([x, z], [x, z]);
        }
        if !filmed {
            if !steers {
                free = watch(&turn);
            }
            show.look(&free);
        }
        show.advance(DT)?;
        if let Some(map) = show.world().next_map.take() {
            show.report();
            return Ok(Some((now, map)));
        }
        frame = show.frame();
        frame.1.bar = show.bar(ASPECT);
        for m in moves.iter().filter(|m| m.at <= now && now < m.at + DT) {
            match m.button {
                Some(Push::Report) => {
                    println!("{now:6.1}  stato");
                    show.report();
                }
                Some(Push::Key(i)) => show.world().shortcut(i),
                Some(Push::Button(b)) => {
                    // Come nella finestra: conta che cosa c'è sotto il puntatore.
                    let under = frame.1.bar.centre(b).and_then(|at| frame.1.bar.under(at));
                    println!("{now:6.1}  barra: {b:?} -> {under:?}");
                    if let Some(Some(b)) = under {
                        show.world().push(b);
                    }
                }
                None => {}
            }
        }
        if frame.1.subtitle != said {
            said.clone_from(&frame.1.subtitle);
            println!("{now:6.1}  \"{}\"", said.as_deref().unwrap_or(""));
        }
        if frame.1.list != listed {
            listed.clone_from(&frame.1.list);
            println!(
                "{now:6.1}  {}",
                listed.as_deref().unwrap_or("-").replace('\n', " | ")
            );
        }
        let t = ((now - turn.at - PRESS) / if turn.throw { FLICK } else { CARRY }).clamp(0.0, 1.0);
        let mut aim = spot(turn.from).lerp(spot(turn.to), t);
        if turn.flag {
            aim.y += lift * (1.0 - t);
        }
        if let (Some(speed), Some(_)) = (turn.pet, pet) {
            // A metà del corpo, avanti e indietro per lo schermo.
            const WIDE: f32 = 0.03;
            let k = (now - turn.at - PRESS).max(0.0) * speed / WIDE;
            let aside = ((k + 1.0).rem_euclid(4.0) - 2.0).abs() - 1.0;
            let far = aim.distance(free.eye);
            aim += glam::Vec3::Y * 2.0 + free.right() * aside * WIDE * far;
        }
        let eye = if show.holds_camera() {
            frame.0.eye
        } else {
            free.eye
        };
        let mut ray = show.lends_hand().then(|| (eye, (aim - eye).normalize()));
        if show.holds_camera() {
            free = frame.0;
            steer = Default::default();
        } else if let Some(g) = turn.steer {
            let world = Some(show.world());
            let (t, before) = (now - turn.at - PRESS, now - DT - turn.at - PRESS);
            let mut pointer = if g.screen {
                free.ray(turn.from, ASPECT)
            } else {
                (aim - free.eye).normalize()
            };
            if (0.0..g.seconds).contains(&t) {
                if before < 0.0 {
                    let grip = match g.kind {
                        'p' => Some(steer::Grip::Land),
                        'r' => Some(steer::Grip::Pivot),
                        _ => None,
                    };
                    if let Some(grip) = grip {
                        steer.hold(grip, land.hit(free.eye, pointer));
                    }
                    let at = free.matrix(ASPECT).project_point3(free.eye + pointer);
                    start = [at.x, at.y];
                    println!(
                        "{now:6.1}  comando {} da {:.1?}",
                        g.kind,
                        free.eye.to_array()
                    );
                }
                let part = DT / g.seconds;
                match g.kind {
                    'p' | 's' => {
                        // Mezzo schermo è alto 360 punti.
                        let k = t / g.seconds;
                        let x = start[0] + g.by[0] * k / 360.0 / ASPECT;
                        pointer = free.ray([x, start[1] - g.by[1] * k / 360.0], ASPECT);
                    }
                    'r' => {
                        let by = (g.by[0] * part, g.by[1] * part);
                        steer.drag(&mut free, by, &land, world);
                    }
                    _ => steer.scroll(g.by[0] * part),
                }
            } else if t >= g.seconds {
                steer.release();
            }
            steer.advance(DT, &mut free, Some(pointer), &land, Some(show.world()));
            let at = steer.anchor().map(|at| (at - free.eye).normalize());
            ray = Some((free.eye, at.unwrap_or(pointer)));
        }
        hand.steering = steer.action();
        if let Some(at) = show.demonstration() {
            ray = Some((frame.0.eye, (at - frame.0.eye).normalize()));
            hand.steering = show.world().hand.action;
        }
        let bounds = |m: &str| stage.renderer.bounds(m);
        let world = Some(show.world());
        hand.advance(DT, ray, &land, &mut frame.1.figures, world, &bounds);
        for m in moves {
            let passes = |t: f32| now < m.at + t && now + DT >= m.at + t;
            if m.clicks.iter().any(|c| passes(c[0])) {
                let held = hand.grab(&frame.1.figures, Some(show.world()), &bounds);
                // Chi è coperto da qualcosa non si riprova a prenderlo.
                if show.world().hand.held != chosen {
                    refused.extend(chosen);
                }
                println!(
                    "{now:6.1}  premuto: {}",
                    if held { "preso" } else { "clic" }
                );
            } else if m.clicks.iter().any(|c| passes(c[1])) {
                hand.release(&land);
                let still = m.from == m.to && m.steer.is_none() && m.pet.is_none_or(|v| v == 0.0);
                if let Some(at) = show.world().let_go(still).filter(|_| steers) {
                    steer.approach(at.into());
                }
            }
        }
        hand::exchange(&mut hand, Some(show.world()), &mut stage.renderer);
        for (town, owner) in &show.world().owners {
            if owners.insert(*town, *owner) != Some(*owner) && i > 0 {
                println!("{now:6.1}  la città {town} passa al giocatore {owner}");
            }
        }
        // Ogni tanto si disegna: è così che si caricano i modelli e le loro misure.
        if i % 10 == 0 {
            stage.draw(&frame);
        }
    }
    show.report();
    stage.save(&frame, output)?;
    Ok(None)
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
    let mut theatre = effects::Theatre::new(effects, Some(scene.ground.clone()));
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

fn play(events: EventLoop<()>, island: Island, script: Option<&str>) -> Result<()> {
    let (scene, show, library) = island.open(script, Baggage::default())?;
    // Senza casse la scena si guarda lo stesso.
    let audio = Audio::live(library);
    let audio = audio.map_err(|e| eprintln!("audio: {e}")).ok();
    window::run(events, scene, Some((island, show, audio)))
}

/// Il doppio clic, o `--game`: la partita dal principio, con gli errori in una finestra.
fn launch(folder: Option<&str>) -> ExitCode {
    launcher::keep_crashes().unwrap_or_else(|e| eprintln!("{e}"));
    // Su macOS il ciclo degli eventi va creato prima di qualsiasi finestra.
    let events = match EventLoop::new() {
        Ok(events) => events,
        Err(e) => {
            eprintln!("errore: {e}");
            return ExitCode::FAILURE;
        }
    };
    let game = match folder.map(launcher::named) {
        Some(Ok(game)) => game,
        Some(Err(e)) => {
            launcher::complain(&e.to_string());
            return ExitCode::from(launcher::NOT_FOUND);
        }
        None => match launcher::game() {
            Some(game) => game,
            None => return ExitCode::SUCCESS,
        },
    };
    let [terrain, program] = launcher::first(&game);
    match play(events, Island::new(&terrain, &program), None) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            launcher::complain(&e.to_string());
            ExitCode::FAILURE
        }
    }
}

/// Dal terminale di Windows i messaggi tornano al terminale.
#[cfg(windows)]
fn attach_console() {
    extern "system" {
        fn AttachConsole(process: u32) -> i32;
    }
    // SAFETY: funzione di kernel32 senza puntatori; se non c'è un terminale fallisce e basta.
    unsafe { AttachConsole(u32::MAX) };
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--version"] => {
            println!("bw2-decomp {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        [file] => {
            let mut scene = Scene::load(file)?;
            // Senza archivio resta il solo terreno.
            if !scene.batches.is_empty() {
                scene = scene.with_actors(file)?;
            }
            window::run(EventLoop::new()?, scene, None)
        }
        [file, "--hand", x, z, seconds, output] => {
            let scene = Scene::load(file)?.with_actors(file)?;
            try_hand(scene, (x.parse()?, z.parse()?), seconds.parse()?, output)
        }
        [file, "--play", script_file, script] => {
            // `partita` comincia l'isola dal principio.
            let script = Some(script).filter(|s| *s != "partita");
            play(EventLoop::new()?, Island::new(file, script_file), script)
        }
        [file, "--play", script_file, script, seconds, output] => {
            let island = Island::new(file, script_file);
            let script = Some(script).filter(|s| *s != "partita");
            let (scene, mut show, library) = island.open(script, Baggage::default())?;
            let steps = (seconds.parse::<f32>()? * 60.0) as u32;
            if output.ends_with(".wav") {
                return record(show, library, steps, output);
            }
            (0..steps).try_for_each(|_| show.advance(1.0 / 60.0))?;
            show.report();
            let mut stage = Stage::new(scene)?;
            for (model, instance) in show.world().taken() {
                stage.renderer.take(&model, &instance);
            }
            stage.save(&show.frame(), output)
        }
        [file, "--play", script_file, script, "--moves", list, seconds, output] => {
            let mut island = Island::new(file, script_file);
            let script = Some(script).filter(|s| *s != "partita");
            let (mut scene, mut show, _) = island.open(script, Baggage::default())?;
            let (moves, seconds) = (moves(list)?, seconds.parse()?);
            let mut start = 0.0;
            while let Some((at, map)) = rehearse(scene, &mut show, &moves, start..seconds, output)?
            {
                start = at;
                (island, scene, show) = island.travel(&map, &mut show)?;
            }
            Ok(())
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
  bw2-viewer                comincia la partita
  bw2-viewer --game CARTELLA_DEL_GIOCO
  bw2-viewer FILE.ter
  bw2-viewer FILE.ter --play FILE.chl SCRIPT [SECONDI USCITA.png|USCITA.wav]
  bw2-viewer FILE.ter --play FILE.chl SCRIPT --moves 'ISTANTE:X,Z>X,Z ...' SECONDI USCITA.png
  bw2-viewer FILE.ter --effects EFFETTO.ves,... X Z SECONDI USCITA.png
  bw2-viewer FILE.ter --hand X Z SECONDI USCITA.png
  bw2-viewer FILE.ter --check-audio
  bw2-viewer FILE.ter --screenshot | --screenshot-start | --screenshot-at X Z  USCITA.png"
            .into()),
    }
}

fn main() -> ExitCode {
    #[cfg(windows)]
    attach_console();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => return launch(None),
        ["--game", folder] => return launch(Some(folder)),
        _ => {}
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("errore: {e}");
            ExitCode::FAILURE
        }
    }
}
