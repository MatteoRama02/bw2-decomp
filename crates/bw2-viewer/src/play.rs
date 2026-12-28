//! Una scena del gioco pilotata dal suo script.

use crate::{actors::Figure, camera::Camera, cast, render::Extras, scene::Scene, Result};
use bw2_script::{native, Program};
use bw2_world::{Game, Thing, World};

pub struct Show {
    game: Game<'static>,
}

impl Show {
    pub fn new(path: &str, script: &str, scene: &Scene) -> Result<Self> {
        // Serve per tutta la vita del programma: se ne carica uno solo.
        let program: &'static Program = Box::leak(Box::new(Program::parse(&std::fs::read(path)?)?));
        let [x, y, z, tx, ty, tz] = scene.camera.unwrap_or([0.0, 100.0, 0.0, 1.0, 90.0, 1.0]);
        let mut world = World::new([x, y, z], [tx, ty, tz]);
        if let Some(studio) = &scene.studio {
            world.clips = studio.clip_info();
        }
        let ground = scene.ground.clone();
        world.ground = Some(Box::new(move |x, z| ground.elevation_at(x, z)));
        let mut game = Game::new(program, world);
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

    pub fn frame(&self) -> (Camera, Extras) {
        let world = &self.game.world;
        let extras = Extras {
            fade: world.fade(),
            widescreen: world.widescreen,
            figures: self.figures(),
        };
        (Camera::from_view(world.view()), extras)
    }

    fn figures(&self) -> Vec<Figure> {
        let world = &self.game.world;
        let figure = |(&id, t): (&u32, &Thing)| {
            let look = cast::look(t.kind, t.sub_kind, id)?;
            let (clip, start) = match (t.animation(), t.walking_since()) {
                (Some(a), _) => a,
                (None, Some(since)) => (look.walk, since),
                // Sfasati, per non muoversi tutti all'unisono.
                (None, None) => (look.idle, -(id as f32) * 0.37),
            };
            Some(Figure {
                model: look.model,
                clip: clip.to_owned(),
                time: world.clock() - start,
                position: t.position,
                facing: t.facing,
                scale: t.scale(),
            })
        };
        world.things().iter().filter_map(figure).collect()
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
