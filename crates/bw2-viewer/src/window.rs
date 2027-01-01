use crate::{
    audio::Audio,
    body::Land,
    camera::Camera,
    hand::{exchange, movable, Hand},
    journey::Island,
    play::Show,
    render::{Extras, Renderer},
    scene::Scene,
    solids::Solids,
    steer::{Grip, Steer},
    toolbar, Result,
};
use bw2_formats::terrain::Terrain;
use glam::Vec3;
use std::{
    collections::HashSet,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalPosition,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};

/// Oltre questo tempo un clic diventa un trascinamento.
const TAP: Duration = Duration::from_millis(350);

struct Gpu {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
}

struct App {
    scene: Option<Scene>,
    show: Option<Show>,
    island: Option<Island>,
    audio: Option<Audio>,
    extras: Extras,
    gpu: Option<Gpu>,
    camera: Camera,
    keys: HashSet<KeyCode>,
    steer: Steer,
    /// Dove si trovava il puntatore quando si è cominciato a girare.
    parked: Option<PhysicalPosition<f64>>,
    /// Quando e dove si è premuto il tasto sinistro.
    pressed: Option<(Instant, Option<PhysicalPosition<f64>>)>,
    /// Posizione del puntatore, in punti dello schermo.
    cursor: Option<PhysicalPosition<f64>>,
    hand: Hand,
    ground: Rc<Terrain>,
    water: f32,
    solids: Solids,
    /// Puntatore, da -1 a 1.
    pointer: Option<[f32; 2]>,
    last: Instant,
    error: Option<String>,
    /// Ultima pressione di Esc: senza salvataggio, per uscire ne servono due.
    escape: Option<Instant>,
}

/// Isola chiesta con Ctrl (o Cmd) e una cifra; lo zero è l'11, l'ultima.
fn island(code: KeyCode) -> Option<u32> {
    Some(match code {
        KeyCode::Digit1 => 1,
        KeyCode::Digit2 => 2,
        KeyCode::Digit3 => 3,
        KeyCode::Digit4 => 4,
        KeyCode::Digit6 => 6,
        KeyCode::Digit7 => 7,
        KeyCode::Digit8 => 8,
        KeyCode::Digit9 => 9,
        KeyCode::Digit0 => 11,
        _ => return None,
    })
}

pub fn run(
    events: EventLoop<()>,
    scene: Scene,
    play: Option<(Island, Show, Option<Audio>)>,
) -> Result<()> {
    let (island, show, audio) = play.map_or((None, None, None), |(island, show, audio)| {
        (Some(island), Some(show), audio)
    });
    println!("WASD per muoversi, Q/E su e giù, Maiusc per accelerare, due volte Esc per uscire");
    println!("Trascina il terreno per spostarti, la rotellina avvicina e allontana");
    println!("Trascina con il tasto centrale o destro per girare attorno a un punto");
    println!("Tieni premuto su un albero, una roccia o una persona per afferrare; lascia in movimento per lanciare");
    let hand = Hand::new(&scene.batches);
    let solids = Solids::new(&scene.batches, movable);
    let (ground, water) = (scene.ground.clone(), scene.terrain.water);
    let mut app = App {
        camera: scene
            .camera
            .map_or_else(|| Camera::overview(scene.terrain.size), Camera::from_map),
        scene: Some(scene),
        show,
        island,
        audio,
        extras: Extras::default(),
        gpu: None,
        keys: HashSet::new(),
        steer: Steer::default(),
        parked: None,
        pressed: None,
        cursor: None,
        hand,
        ground,
        water,
        solids,
        pointer: None,
        last: Instant::now(),
        error: None,
        escape: None,
    };
    events.run_app(&mut app)?;
    app.error.map_or(Ok(()), |e| Err(e.into()))
}

fn start(event_loop: &ActiveEventLoop, scene: Scene) -> Result<Gpu> {
    let attributes = Window::default_attributes()
        .with_title("bw2-decomp")
        .with_inner_size(winit::dpi::LogicalSize::new(1280, 720));
    let window = Arc::new(event_loop.create_window(attributes)?);
    let instance = wgpu::Instance::default();
    let surface = instance.create_surface(window.clone())?;
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: Some(&surface),
        force_fallback_adapter: false,
    }))
    .ok_or("nessuna GPU disponibile")?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&crate::device_descriptor(&adapter), None))?;
    let size = window.inner_size();
    let mut config = surface
        .get_default_config(&adapter, size.width.max(1), size.height.max(1))
        .ok_or("finestra non supportata dalla GPU")?;
    if let Some(f) = surface
        .get_capabilities(&adapter)
        .formats
        .into_iter()
        .find(|f| f.is_srgb())
    {
        config.format = f;
    }
    surface.configure(&device, &config);
    let renderer = Renderer::new(&device, &queue, config.format, scene);
    Ok(Gpu {
        window,
        surface,
        config,
        device,
        queue,
        renderer,
    })
}

impl App {
    fn advance(&mut self) -> Result<()> {
        let dt = self.last.elapsed().as_secs_f32().min(0.1);
        self.last = Instant::now();
        self.extras = Extras::default();
        self.travel()?;
        let filmed = self.follow_show(dt)?;
        if !filmed {
            self.fly(dt);
        }
        let idle = self.show.as_ref().is_some_and(|s| !s.lends_hand());
        let shown = self.show.as_ref().and_then(Show::demonstration);
        if filmed {
            self.pivot(false);
            self.steer = Steer::default();
        }
        let Some(g) = &mut self.gpu else {
            return Ok(());
        };
        let aspect = g.config.width as f32 / g.config.height as f32;
        let height = |x, z| self.ground.elevation_at(x, z);
        let land = Land {
            height: &height,
            water: self.water,
            solids: &self.solids,
        };
        let pointer = self.pointer.filter(|_| !idle);
        let mut ray = pointer.map(|p| self.camera.ray(p, aspect));
        if !filmed {
            let world = self.show.as_mut().map(Show::world);
            self.steer.advance(dt, &mut self.camera, ray, &land, world);
            ray = pointer.map(|p| self.camera.ray(p, aspect));
        }
        // La mano può essere ferma su un punto, o mostrare come si fa.
        if let Some(at) = shown.or(self.steer.anchor()) {
            ray = Some((at - self.camera.eye).normalize_or(self.camera.forward()));
        }
        let world = self.show.as_mut().map(Show::world);
        self.hand.steering = match (&world, shown) {
            (Some(w), Some(_)) => w.hand.action,
            _ => self.steer.action(),
        };
        self.hand.advance(
            dt,
            ray.map(|r| (self.camera.eye, r)),
            &land,
            &mut self.extras.figures,
            world,
            &|m| g.renderer.bounds(m),
        );
        let world = self.show.as_mut().map(Show::world);
        exchange(&mut self.hand, world, &mut g.renderer);
        g.window.set_cursor_visible(idle || self.pointer.is_none());
        Ok(())
    }

    /// Se si tiene premuto Ctrl o Cmd.
    fn command(&self) -> bool {
        [
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::SuperLeft,
            KeyCode::SuperRight,
        ]
        .iter()
        .any(|k| self.keys.contains(k))
    }

    /// Se gli script hanno chiesto un'altra isola, ci si va.
    fn travel(&mut self) -> Result<()> {
        let (Some(show), Some(island)) = (&mut self.show, &self.island) else {
            return Ok(());
        };
        let Some(map) = show.world().next_map.take() else {
            return Ok(());
        };
        if let Some(audio) = &mut self.audio {
            audio.silence();
        }
        show.report();
        let (island, scene, show) = island.travel(&map, show)?;
        if let Some(c) = scene.camera {
            self.camera = Camera::from_map(c);
        }
        self.hand = Hand::new(&scene.batches);
        self.solids = Solids::new(&scene.batches, movable);
        self.ground = scene.ground.clone();
        self.water = scene.terrain.water;
        self.steer = Steer::default();
        self.pressed = None;
        if let Some(g) = &mut self.gpu {
            g.renderer = Renderer::new(&g.device, &g.queue, g.config.format, scene);
        }
        (self.island, self.show) = (Some(island), Some(show));
        // Il tempo del caricamento non conta.
        self.last = Instant::now();
        Ok(())
    }

    /// Manda avanti la scena; vero se è lei a tenere la telecamera.
    fn follow_show(&mut self, dt: f32) -> Result<bool> {
        if let Some(show) = &mut self.show {
            if !show.holds_camera() {
                show.look(&self.camera);
            }
            show.advance(dt)?;
            for sound in show.sounds() {
                if let Some(audio) = &mut self.audio {
                    audio.play(sound);
                }
            }
            let (camera, extras) = show.frame();
            self.extras = extras;
            if let Some(g) = &self.gpu {
                self.extras.bar = show.bar(g.config.width as f32 / g.config.height as f32);
            }
            let holds = show.holds_camera();
            if show.finished() {
                show.report();
                self.show = None;
                self.extras = Extras::default();
            }
            if holds {
                self.camera = camera;
            }
            return Ok(holds);
        }
        Ok(false)
    }

    fn fly(&mut self, dt: f32) {
        let axis =
            |a, b| f32::from(i8::from(self.keys.contains(&a)) - i8::from(self.keys.contains(&b)));
        let fast = if self.keys.contains(&KeyCode::ShiftLeft) {
            4.0
        } else {
            1.0
        };
        let direction = self.camera.forward() * axis(KeyCode::KeyW, KeyCode::KeyS)
            + self.camera.right() * axis(KeyCode::KeyD, KeyCode::KeyA)
            + Vec3::Y * axis(KeyCode::KeyE, KeyCode::KeyQ);
        self.camera.eye += direction * 120.0 * fast * dt;
    }

    /// Dove il puntatore tocca il terreno.
    fn touched(&self) -> Option<Vec3> {
        let g = self.gpu.as_ref()?;
        let aspect = g.config.width as f32 / g.config.height as f32;
        let height = |x, z| self.ground.elevation_at(x, z);
        let land = Land {
            height: &height,
            water: self.water,
            solids: &self.solids,
        };
        land.hit(self.camera.eye, self.camera.ray(self.pointer?, aspect))
    }

    fn camera_free(&self) -> bool {
        self.show.as_ref().is_none_or(|s| !s.holds_camera())
    }

    fn press(&mut self, state: ElementState) {
        if state == ElementState::Released {
            if !self.steer.turning() {
                self.steer.release();
            }
            if let (Some((when, at)), Some(show)) = (self.pressed.take(), &mut self.show) {
                let moved = at.zip(self.cursor);
                let moved = moved.map_or(0.0, |(a, b)| (a.x - b.x).hypot(a.y - b.y));
                let still = when.elapsed() < TAP && moved < 12.0;
                if let Some(at) = show.world().let_go(still) {
                    self.steer.approach(at.into());
                }
            }
            let height = |x, z| self.ground.elevation_at(x, z);
            self.hand.release(&Land {
                height: &height,
                water: self.water,
                solids: &self.solids,
            });
        } else if self.push() {
            self.pressed = None;
        } else if let Some(g) = &mut self.gpu {
            self.pressed = Some((Instant::now(), self.cursor));
            let world = self.show.as_mut().map(Show::world);
            let bounds = |m: &str| g.renderer.bounds(m);
            let held = self.hand.grab(&self.extras.figures, world, &bounds);
            if !held && self.camera_free() && !self.steer.turning() {
                self.steer.hold(Grip::Land, self.touched());
            }
        }
        self.wake();
    }

    /// Preme ciò che sta sulla Barra strumenti; vero se il puntatore è sopra di essa.
    fn push(&mut self) -> bool {
        let (Some(g), Some(at), Some(show)) = (&self.gpu, self.pointer, &mut self.show) else {
            return false;
        };
        let aspect = g.config.width as f32 / g.config.height as f32;
        let Some(button) = self.extras.bar.under(toolbar::point(at, aspect)) else {
            return false;
        };
        if let Some(button) = button {
            show.world().push(button);
        }
        true
    }

    /// Comincia o smette di girare attorno al punto indicato. Il puntatore intanto resta fermo:
    /// dove il sistema non lo permette, torna al suo posto alla fine.
    fn pivot(&mut self, start: bool) {
        if start && self.camera_free() {
            self.steer.hold(Grip::Pivot, self.touched());
        } else if !start && self.steer.turning() {
            self.steer.release();
        }
        let turning = self.steer.turning();
        if let Some(g) = &self.gpu {
            if turning && self.parked.is_none() {
                self.parked = self.cursor;
                if g.window.set_cursor_grab(CursorGrabMode::Locked).is_err() {
                    let _ = g.window.set_cursor_grab(CursorGrabMode::Confined);
                }
            } else if let (false, Some(at)) = (turning, self.parked.take()) {
                let _ = g.window.set_cursor_grab(CursorGrabMode::None);
                let _ = g.window.set_cursor_position(at);
            }
        }
        self.wake();
    }

    fn redraw(&mut self) -> Result<()> {
        self.advance()?;
        let Some(g) = &mut self.gpu else {
            return Ok(());
        };
        let frame = match g.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                g.surface.configure(&g.device, &g.config);
                g.window.request_redraw();
                return Ok(());
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let mut encoder = g.device.create_command_encoder(&Default::default());
        let view = frame.texture.create_view(&Default::default());
        g.renderer.draw(
            &g.device,
            &g.queue,
            &mut encoder,
            &view,
            (g.config.width, g.config.height),
            (&self.camera, &self.extras),
        );
        g.queue.submit([encoder.finish()]);
        frame.present();
        // Si ridisegna solo quando serve: da fermi il consumo è quasi nullo.
        if !self.keys.is_empty() || self.show.is_some() || self.hand.busy() || self.steer.busy() {
            g.window.request_redraw();
        }
        Ok(())
    }

    fn wake(&mut self) {
        if let Some(g) = &self.gpu {
            g.window.request_redraw();
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Some(scene) = self.scene.take() else {
            return;
        };
        match start(event_loop, scene) {
            Ok(g) => {
                self.gpu = Some(g);
                self.last = Instant::now();
            }
            Err(e) => {
                self.error = Some(e.to_string());
                event_loop.exit();
            }
        }
        self.wake();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(false) => {
                self.keys.clear();
                self.press(ElementState::Released);
                self.pivot(false);
            }
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                if let Some(g) = &mut self.gpu {
                    (g.config.width, g.config.height) = (size.width, size.height);
                    g.surface.configure(&g.device, &g.config);
                }
                self.wake();
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => self.press(state),
            WindowEvent::MouseInput {
                button: MouseButton::Right | MouseButton::Middle,
                state,
                ..
            } => self.pivot(state == ElementState::Pressed),
            WindowEvent::MouseWheel { delta, .. } => {
                self.steer.scroll(match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    // Il trackpad scorre in punti.
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                });
                self.wake();
            }
            // Mentre si gira la mano resta dov'è.
            WindowEvent::CursorMoved { .. } if self.steer.turning() => {}
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Some(position);
                if let Some(g) = &self.gpu {
                    let (w, h) = (g.config.width as f32, g.config.height as f32);
                    let (x, y) = (position.x as f32 / w, position.y as f32 / h);
                    self.pointer = Some([x * 2.0 - 1.0, 1.0 - y * 2.0]);
                }
                self.wake();
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer = None;
                self.wake();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                if code == KeyCode::Escape {
                    if event.state == ElementState::Pressed && !event.repeat {
                        let last = self.escape.replace(Instant::now());
                        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
                            event_loop.exit();
                        }
                    }
                } else if let (true, false, Some(n), Some(show)) = (
                    event.state == ElementState::Pressed && self.command(),
                    event.repeat,
                    island(code),
                    &mut self.show,
                ) {
                    show.world().next_map = Some(format!("Land{n}.bwe"));
                    self.wake();
                } else if event.state == ElementState::Released {
                    self.keys.remove(&code);
                } else {
                    if self.keys.is_empty() {
                        self.last = Instant::now();
                    }
                    let again = !self.keys.insert(code);
                    if let (KeyCode::KeyL, false, Some(show)) = (code, again, &mut self.show) {
                        if show.lends_hand() {
                            show.world().toggle_leash();
                        }
                    }
                    const MENUS: [KeyCode; 6] = [
                        KeyCode::F1,
                        KeyCode::F2,
                        KeyCode::F3,
                        KeyCode::F4,
                        KeyCode::F5,
                        KeyCode::F6,
                    ];
                    let menu = MENUS.iter().position(|&k| k == code);
                    if let (Some(menu), false, Some(show)) = (menu, again, &mut self.show) {
                        show.world().shortcut(menu);
                    }
                    self.wake();
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.redraw() {
                    self.error = Some(e.to_string());
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        let DeviceEvent::MouseMotion { delta: (x, y) } = event else {
            return;
        };
        if self.steer.turning() {
            let height = |x, z| self.ground.elevation_at(x, z);
            let land = Land {
                height: &height,
                water: self.water,
                solids: &self.solids,
            };
            let world = self.show.as_mut().map(Show::world);
            let delta = (x as f32, y as f32);
            self.steer.drag(&mut self.camera, delta, &land, world);
            self.wake();
        }
    }
}
