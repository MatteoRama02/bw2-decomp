use crate::{
    audio::Audio,
    camera::Camera,
    play::Show,
    render::{Extras, Renderer},
    scene::Scene,
    Result,
};
use glam::Vec3;
use std::{collections::HashSet, sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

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
    audio: Option<Audio>,
    extras: Extras,
    gpu: Option<Gpu>,
    camera: Camera,
    keys: HashSet<KeyCode>,
    dragging: bool,
    last: Instant,
    error: Option<String>,
}

pub fn run(scene: Scene, play: Option<(Show, Option<Audio>)>) -> Result<()> {
    let (show, audio) = play.map_or((None, None), |(show, audio)| (Some(show), audio));
    println!("WASD per muoversi, Q/E su e giù, Maiusc per accelerare, trascina per guardare, Esc per uscire");
    let mut app = App {
        camera: scene
            .camera
            .map_or_else(|| Camera::overview(scene.terrain.size), Camera::from_map),
        scene: Some(scene),
        show,
        audio,
        extras: Extras::default(),
        gpu: None,
        keys: HashSet::new(),
        dragging: false,
        last: Instant::now(),
        error: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    app.error.map_or(Ok(()), |e| Err(e.into()))
}

fn start(event_loop: &ActiveEventLoop, scene: Scene) -> Result<Gpu> {
    let attributes = Window::default_attributes()
        .with_title("bw2-viewer")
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
            let holds = show.holds_camera();
            if show.finished() {
                show.report();
                self.show = None;
                self.extras = Extras::default();
            }
            if holds {
                self.camera = camera;
                return Ok(());
            }
        }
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
        Ok(())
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
        if !self.keys.is_empty() || self.show.is_some() {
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
                self.dragging = false;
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
            } => self.dragging = state == ElementState::Pressed,
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                if code == KeyCode::Escape {
                    event_loop.exit();
                } else if event.state == ElementState::Released {
                    self.keys.remove(&code);
                } else {
                    if self.keys.is_empty() {
                        self.last = Instant::now();
                    }
                    self.keys.insert(code);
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
        if let (true, DeviceEvent::MouseMotion { delta: (x, y) }) = (self.dragging, event) {
            self.camera.turn(x as f32 * 0.003, -y as f32 * 0.003);
            self.wake();
        }
    }
}
