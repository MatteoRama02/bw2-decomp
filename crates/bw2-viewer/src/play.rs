//! Una scena del gioco pilotata dal suo script.

use crate::{camera::Camera, render::Overlay, scene::Scene, Result};
use bw2_script::{native, Program};
use bw2_world::{Game, World};

pub struct Show {
    game: Game<'static>,
}

impl Show {
    pub fn new(path: &str, script: &str, scene: &Scene) -> Result<Self> {
        // Serve per tutta la vita del programma: se ne carica uno solo.
        let program: &'static Program = Box::leak(Box::new(Program::parse(&std::fs::read(path)?)?));
        let [x, y, z, tx, ty, tz] = scene.camera.unwrap_or([0.0, 100.0, 0.0, 1.0, 90.0, 1.0]);
        let mut game = Game::new(program, World::new([x, y, z], [tx, ty, tz]));
        game.vm
            .start(script, &[])
            .ok_or_else(|| format!("script {script} assente"))?;
        Ok(Self { game })
    }

    pub fn advance(&mut self, dt: f32) -> Result<()> {
        Ok(self.game.advance(dt)?)
    }

    pub fn finished(&self) -> bool {
        self.game.finished()
    }

    /// Vero finché la scena decide dove guardare.
    pub fn holds_camera(&self) -> bool {
        self.game.world.camera_taken
    }

    pub fn look(&mut self, camera: &Camera) {
        self.game
            .world
            .look(camera.eye.into(), (camera.eye + camera.forward()).into());
    }

    pub fn frame(&self) -> (Camera, Overlay) {
        let world = &self.game.world;
        let overlay = Overlay {
            fade: world.fade(),
            widescreen: world.widescreen,
        };
        (Camera::from_view(world.view()), overlay)
    }

    /// Elenca le funzioni del gioco che la scena ha chiesto e che non esistono ancora.
    pub fn report(&self) {
        let running: Vec<&str> = self
            .game
            .vm
            .tasks()
            .iter()
            .map(|t| t.script.name.as_str())
            .collect();
        println!("in corso: {}", running.join(", "));
        let mut missing: Vec<_> = self.game.world.missing.iter().collect();
        missing.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
        for (id, count) in missing {
            println!("  manca {} (x{count})", native(*id).map_or("?", |n| n.name));
        }
    }
}
