//! Una scena del gioco pilotata dal suo script.

use crate::{
    actors::Figure,
    audio::Library,
    camera::Camera,
    cast,
    effects::{Blend, Facing, Sprite, Theatre},
    render::Extras,
    scene::Scene,
    sky::Light,
    stage::{self, Stage},
    toolbar::{self, Bar, Words},
    Result,
};
use bw2_formats::text::Line;
use bw2_script::{native, Program};
use bw2_world::toolbar::OBJECTIVES;
use bw2_world::{Baggage, Game, Sound, Take, Thing, World, ACT, MOVE, TURN};
use std::{collections::HashMap, path::Path};

/// Velocità con cui sono state disegnate le animazioni di passo e di corsa.
const WALK_SPEED: f32 = 1.4;
const RUN_SPEED: f32 = 5.5;
const RUN_FROM: f32 = 2.5;

/// Toglie da una battuta le indicazioni di regia fra parentesi quadre.
pub fn spoken(text: &str) -> String {
    let mut inside = false;
    let keep = |c: &char| {
        let hidden = inside || *c == '[';
        inside = hidden && *c != ']';
        !hidden
    };
    text.chars().filter(keep).collect()
}

/// Riquadro di `handicons.dds`, che ne ha quattro per quattro.
const fn tile(column: u8, row: u8) -> [f32; 4] {
    [column as f32 * 0.25, row as f32 * 0.25, 0.25, 0.25]
}

/// Mouse con il tasto sinistro acceso. Nel riquadro è acceso il destro: qui va specchiato.
const PRESS: [f32; 4] = [0.5, 0.5, -0.25, 0.25];

/// Mouse che mostra come si dà un comando.
fn mouse(action: u32, now: f32) -> Option<[f32; 4]> {
    // La rotellina è disegnata in quattro momenti.
    let step = (now * 6.0) as u32 % 4;
    match action {
        MOVE | ACT => Some(PRESS),
        ZOOM_IN => Some(tile(step as u8, 3)),
        ZOOM_OUT => Some(tile(3 - step as u8, 3)),
        TURN => Some(tile(3, 2)),
        _ => None,
    }
}
const ZOOM_IN: u32 = 2;
const ZOOM_OUT: u32 = 3;

/// Freccia verso cui trascinare, riconosciuta dalle battute che accompagnano ogni variante.
fn arrow(action: u32, style: u32) -> Option<[f32; 4]> {
    if !matches!(action, MOVE | TURN) {
        return None;
    }
    match style {
        1 | 5 => Some(tile(0, 0)),
        2 => Some(tile(2, 0)),
        3 | 6 => Some(tile(1, 0)),
        4 => Some(tile(3, 0)),
        _ => None,
    }
}

pub struct Show {
    game: Game<'static>,
    lines: Vec<Line>,
    /// Riga di ogni testo, per nome.
    names: HashMap<String, usize>,
    theatre: Option<Theatre>,
    stage: Stage,
    skies: HashMap<String, bw2_formats::sky::Sky>,
}

impl Show {
    pub fn new(
        path: &Path,
        script: &str,
        scene: &Scene,
        library: &Library,
        baggage: Baggage,
    ) -> Result<Self> {
        // Resta in memoria fino alla fine: se ne carica uno per isola.
        let program: &'static Program = Box::leak(Box::new(Program::parse(&std::fs::read(path)?)?));
        let [x, y, z, tx, ty, tz] = scene.camera.unwrap_or([0.0, 100.0, 0.0, 1.0, 90.0, 1.0]);
        let mut world = World::new([x, y, z], [tx, ty, tz]);
        if let Some(studio) = &scene.studio {
            world.clips = studio.clip_info();
        }
        if !library.lines.is_empty() {
            world.sounds.lines = library.line_seconds();
            world.sounds.names = library.lines.iter().map(|l| l.name.clone()).collect();
        }
        let speaker = |l: &Line| match l.speaker.as_str() {
            "GOOD_ADVISOR" => 1,
            "EVIL_ADVISOR" => 2,
            _ => 0,
        };
        world.advisors.speakers = library.lines.iter().map(speaker).collect();
        let names: HashMap<&str, usize> = library
            .lines
            .iter()
            .enumerate()
            .map(|(i, l)| (l.name.as_str(), i))
            .collect();
        world.advisors.acts = stage::acts(&scene.acts, |name| names.get(name).copied());
        for act in &mut world.advisors.acts {
            // Di ogni scena c'è l'animazione di uno dei due consiglieri, o di entrambi.
            let known = |who| world.clips.get(&stage::clip(who, &act.clip));
            let found = (0..2).find_map(known);
            act.seconds = found.map_or(0.0, |c| c.seconds);
        }
        world.moves = stage::moves(&scene.moves);
        for (name, frames) in &scene.demos {
            let take = |f: &bw2_formats::demo::Frame| Take {
                time: f.time,
                hand: f.hand,
                eye: f.eye,
                focus: f.focus,
            };
            let takes = frames.iter().map(take).collect();
            world.demos.insert(name.clone(), takes);
        }
        world.sounds.lengths = library.lengths();
        world.sounds.cues.clone_from(&library.cues);
        world.fixtures.clone_from(&scene.fixtures);
        world.plans.clone_from(&scene.plans);
        world.settlements.extend(&scene.settlements);
        world.lodes.clone_from(&scene.lodes);
        world.walls.lines.clone_from(&scene.walls);
        world.walls.gates.clone_from(&scene.gates);
        world.player_town = scene.player_town;
        world.owners.clone_from(&scene.owners);
        world.tribes.clone_from(&scene.tribes);
        world.soldiers.clone_from(&scene.soldiers);
        world.catapults.clone_from(&scene.catapults);
        world.walls.blocks.clone_from(&scene.blocks);
        if let Some(minutes) = scene.day {
            world.sky.day = minutes;
        }
        world.toolbar.artefacts.clone_from(&scene.artefacts);
        world.costs.clone_from(&scene.costs);
        world.water = scene.terrain.water;
        let ground = scene.ground.clone();
        world.ground = Some(Box::new(move |x, z| ground.elevation_at(x, z)));
        for p in &scene.people {
            world.settle(p.kind, p.child, p.at, p.town);
        }
        world.unpack(baggage);
        let mut game = Game::new(program, world);
        // Alcune scene contano su oggetti preparati da altri script: si avviano nell'ordine dato.
        // `NOME=VALORE` prepara una variabile, per cominciare da metà partita;
        // `NOME=@SPECIE/X/Z/CRESCITA` ci mette la creatura di chi gioca.
        for name in script.split(',') {
            // Per cominciare da metà partita: la Barra strumenti c'è già.
            if name == "#barra" {
                game.world.toolbar.present = true;
                continue;
            }
            // `#catapulta=X/Z` ne schiera una di chi gioca.
            if let Some(place) = name.strip_prefix("#catapulta=") {
                let place = place.split_once('/').ok_or("catapulta: servono x e z")?;
                game.world
                    .park([place.0.parse::<f32>()?, place.1.parse::<f32>()?]);
                continue;
            }
            // `#plotone=TIPO/X/Z/UOMINI` schiera dei soldati, con il tipo numerato come negli script.
            if let Some(troop) = name.strip_prefix("#plotone=") {
                let v = troop.split('/').map(str::parse::<f32>);
                let v = v.collect::<std::result::Result<Vec<_>, _>>()?;
                let [kind, x, z, men] = v[..] else {
                    return Err("plotone: servono tipo, x, z e uomini".into());
                };
                game.world.station(kind as usize, [x, z], men as usize);
                continue;
            }
            if let Some((name, value)) = name.split_once('=') {
                let value = match value.strip_prefix('@') {
                    Some(pet) => {
                        let v = pet.split('/').map(str::parse::<f32>);
                        let v = v.collect::<std::result::Result<Vec<_>, _>>()?;
                        let [species, x, z, growth] = v[..] else {
                            return Err("creatura: servono specie, x, z e crescita".into());
                        };
                        game.world.adopt_pet(species as u32, [x, 0.0, z], growth)
                    }
                    None => bw2_script::vm::Value::float(value.parse()?),
                };
                if !game.vm.set_global(name, value) {
                    return Err(format!("variabile {name} assente").into());
                }
                continue;
            }
            game.vm
                .start(name, &[])
                .ok_or_else(|| format!("script {name} assente"))?;
        }
        let lines = library.lines.clone();
        let theatre = scene.effects.clone();
        let theatre = theatre.map(|e| Theatre::new(e, Some(scene.ground.clone())));
        Ok(Self {
            game,
            names: (0..)
                .zip(&lines)
                .map(|(i, l)| (l.name.clone(), i))
                .collect(),
            lines,
            theatre,
            stage: Stage::default(),
            skies: scene.skies.clone(),
        })
    }

    pub fn advance(&mut self, dt: f32) -> Result<()> {
        self.game.advance(dt)?;
        if let Some(t) = &mut self.theatre {
            t.advance(dt, self.game.world.things());
        }
        self.stage.advance(dt, &self.game.world);
        Ok(())
    }

    pub fn world(&mut self) -> &mut World {
        &mut self.game.world
    }

    /// Suoni chiesti dall'ultima volta.
    pub fn sounds(&mut self) -> Vec<Sound> {
        std::mem::take(&mut self.game.world.sounds.queue)
    }

    pub fn finished(&self) -> bool {
        self.game.finished()
    }

    /// Vero finché la scena decide dove guardare.
    pub fn holds_camera(&self) -> bool {
        self.game.world.camera_taken
    }

    /// Vero se chi gioca può usare la mano.
    pub fn lends_hand(&self) -> bool {
        !self.holds_camera() || self.game.world.camera_shared
    }

    /// Punto toccato dalla mano mentre mostra un comando.
    pub fn demonstration(&self) -> Option<glam::Vec3> {
        self.game.world.demonstration().map(Into::into)
    }

    pub fn look(&mut self, camera: &Camera) {
        self.game
            .world
            .look(camera.eye.into(), (camera.eye + camera.forward()).into());
    }

    pub fn frame(&self) -> (Camera, Extras) {
        let world = &self.game.world;
        let mut sprites = self.theatre.as_ref().map_or(Vec::new(), Theatre::sprites);
        sprites.extend(self.hints());
        sprites.extend(self.leash());
        let camera = Camera::from_view(world.view());
        let mut figures = self.figures();
        let seconds = |clip: &str| Some(world.clips.get(clip)?.seconds);
        figures.extend(self.stage.figures(world, &camera, seconds));
        let mut light = Light::at(world.sky.hour());
        if let Some((name, much)) = world.sky.special() {
            if let Some(sky) = self.skies.get(name) {
                light = light.under(sky, much);
            }
        }
        let extras = Extras {
            light,
            fade: world.fade(),
            widescreen: world.widescreen,
            figures,
            subtitle: self.subtitle(),
            list: self.list(),
            bar: Bar::default(),
            sprites,
        };
        (camera, extras)
    }

    /// La Barra strumenti su uno schermo con queste proporzioni.
    pub fn bar(&self, aspect: f32) -> Bar {
        let words = Words {
            lines: &self.lines,
            names: &self.names,
        };
        let goals = || self.goals().unwrap_or_default();
        let world = &self.game.world;
        let read = world.toolbar.open && world.toolbar.tab == OBJECTIVES;
        let goals = if read { goals() } else { Vec::new() };
        toolbar::lay_out(world, &words, &goals, aspect)
    }

    fn subtitle(&self) -> Option<String> {
        let world = &self.game.world;
        // Senza battute si legge il nome della pergamena indicata.
        let title = || world.things().get(&world.hand.over?)?.title;
        let line = self.lines.get(world.sounds.line().or_else(title)?)?;
        Some(spoken(&line.text))
    }

    /// Tributi e obiettivi, uno per riga.
    fn list(&self) -> Option<String> {
        let world = &self.game.world;
        let mut rows = Vec::new();
        if world.tribute_shown && !world.widescreen {
            rows.push(format!("Tributi: {:.0}", world.tribute));
        }
        rows.extend(world.sundial().map(|t| format!("Ora: {t}")));
        rows.extend(
            world
                .drafting()
                .map(|n| format!("Dimensioni del plotone: {n}")),
        );
        rows.extend(self.goals()?);
        (!rows.is_empty()).then(|| rows.join("\n"))
    }

    fn goals(&self) -> Option<Vec<String>> {
        let world = &self.game.world;
        let mut rows = Vec::new();
        for e in world.visible_objectives() {
            let mut text = spoken(&self.lines.get(e.line)?.text);
            if let Some(value) = e.value {
                for mark in ["%i", "%d"] {
                    text = text.replace(mark, &value.to_string());
                }
            }
            let mark = if e.done { "[x]" } else { "[  ]" };
            rows.push(format!("{}{mark} {}", "    ".repeat(e.depth), text.trim()));
        }
        Some(rows)
    }

    /// Mouse disegnato accanto alla mano, o sopra un oggetto, quando uno script suggerisce un
    /// comando.
    fn hints(&self) -> Vec<Sprite> {
        let world = &self.game.world;
        if world.camera_taken && world.demonstration().is_none() {
            return Vec::new();
        }
        let eye = world.view().eye.into();
        let mut out = Vec::new();
        let mut add = |at: [f32; 3], above: f32, uv: [f32; 4]| {
            let at = glam::Vec3::from(at);
            let size = at.distance(eye) * 0.045;
            out.push(Sprite {
                texture: "handicons.dds".into(),
                centre: at + glam::Vec3::Y * size * above,
                half: [size; 2],
                angle: 0.0,
                facing: Facing::Screen,
                uv,
                colour: [1.0; 4],
                blend: Blend::Over,
            });
        };
        if let Some((action, style)) = world.hand.hint() {
            let at = world.hand.position;
            if let Some(uv) = mouse(action, world.now()) {
                add(at, 5.0, uv);
            }
            if let Some(uv) = arrow(action, style) {
                add(at, 7.0, uv);
            }
        }
        for at in world.icons() {
            add(at, 2.5, PRESS);
        }
        out
    }

    /// Il guinzaglio: un nastro luminoso che pende un poco.
    fn leash(&self) -> Vec<Sprite> {
        const PIECES: usize = 12;
        let Some(ends) = self.game.world.leash() else {
            return Vec::new();
        };
        let [from, to] = ends.map(glam::Vec3::from);
        let sag = from.distance(to) * 0.12;
        let at = |i: usize| {
            let k = i as f32 / PIECES as f32;
            from.lerp(to, k) - glam::Vec3::Y * sag * 4.0 * k * (1.0 - k)
        };
        let piece = |i| {
            let (a, b) = (at(i), at(i + 1));
            Sprite {
                texture: "aleash.dds".into(),
                centre: (a + b) / 2.0,
                half: [a.distance(b) / 2.0, 0.45],
                angle: 0.0,
                facing: Facing::Strip(b - a),
                uv: [0.0, 0.0, 1.0, 1.0],
                colour: [0.6, 0.8, 1.0, 0.9],
                blend: Blend::Add,
            }
        };
        (0..PIECES).map(piece).collect()
    }

    fn figures(&self) -> Vec<Figure> {
        let world = &self.game.world;
        let figure = |(&id, t): (&u32, &Thing)| -> Option<Vec<Figure>> {
            let look = match t.variant {
                Some(variant) if t.is_person() => cast::variant(variant, id),
                _ => cast::look(t.kind, t.sub_kind, id),
            };
            let model = match (&t.mesh, look) {
                (None, None) if t.creature.is_some() => t.creature.as_ref()?.model,
                (Some(mesh), _) => mesh.as_str(),
                (None, Some(look)) => look.model,
                (None, None) => cast::prop(t.kind, t.sub_kind)?,
            };
            let now = world.motion();
            let own = t.creature.as_ref().map(|c| c.clip(t.walking().is_some()));
            let (clip, time) = match (t.animation(), t.walking(), look) {
                (None, walking, None) if own.is_some() => (
                    own.as_deref().unwrap_or_default(),
                    walking.unwrap_or(now + id as f32 * 0.37),
                ),
                (None, .., Some(_)) if t.is_dead() => ("a_p_dead1", 0.0),
                (Some((clip, time)), ..) => (clip, time),
                (None, Some(time), Some(look)) => {
                    // L'animazione tiene il passo della velocità scelta dallo script.
                    let (clip, natural) = if t.speed() > RUN_FROM {
                        (look.run, RUN_SPEED)
                    } else {
                        (look.walk, WALK_SPEED)
                    };
                    (
                        t.gait.as_deref().unwrap_or(clip),
                        time * t.speed() / natural,
                    )
                }
                // Sfasati, per non muoversi tutti all'unisono.
                (None, None, Some(look)) => (look.idle, now + id as f32 * 0.37),
                (None, Some(time), None) if t.kind == bw2_world::ENGINE => {
                    ("a_greek_catapult_walk", time)
                }
                (None, _, None) => ("", 0.0),
            };
            let [pitch, roll] = t.tilt();
            let tilt =
                glam::Quat::from_rotation_x(-t.lean() - pitch) * glam::Quat::from_rotation_z(roll);
            let figure = Figure {
                model: model.to_owned(),
                clip: clip.to_owned(),
                time,
                position: t.position,
                facing: t.facing,
                scale: t.scale(),
                id: Some(id),
                person: t.is_person(),
                tilt,
                virtue: t.creature.as_ref().map_or(0.0, |c| c.virtue()),
                rise: t.rise(),
                tool: t.tool,
                holder: t.holder,
                fading: None,
            };
            if t.copies.is_empty() {
                return Some(vec![figure]);
            }
            let copy = |offset: &[f32; 3]| Figure {
                position: std::array::from_fn(|i| t.position[i] + offset[i]),
                ..figure.clone()
            };
            Some(t.copies.iter().map(copy).collect())
        };
        let things = world
            .things()
            .iter()
            .filter(|(_, t)| !t.limbo && !t.is_still());
        let mut all: Vec<Figure> = things.filter_map(figure).flatten().collect();
        let extra = |(model, position): (String, [f32; 3]), turn: f32, scale| Figure {
            model,
            clip: String::new(),
            time: 0.0,
            position,
            facing: turn.sin_cos().into(),
            scale,
            id: None,
            person: false,
            tilt: glam::Quat::IDENTITY,
            virtue: 0.0,
            rise: 1.0,
            tool: None,
            holder: None,
            fading: None,
        };
        // Il modello della freccia punta verso l'alto, gli altri guardano verso -z. A grandezza
        // naturale dall'alto non si vedrebbe.
        all.extend(world.arrows().map(|(at, [x, y, z])| Figure {
            tilt: glam::Quat::from_rotation_x(y.atan2(x.hypot(z)) - std::f32::consts::FRAC_PI_2),
            facing: [x, z],
            ..extra(("m_genericarrow".into(), at), 0.0, 3.0)
        }));
        all.extend((world.rocks()).map(|at| extra(("m_greek_catapult_ammo".into(), at), 0.0, 1.5)));
        // La pianta che si può prendere, in miniatura sul Centro città: gira su se stessa.
        let turn = world.motion() * 0.8;
        all.extend(world.blueprint().map(|plan| extra(plan, turn, 0.35)));
        // La bandiera in mano; quella vera resta dov'è finché non la si posa.
        all.extend(world.banner().map(|flag| extra(flag, 0.0, 1.0)));
        all
    }

    /// Elenca le funzioni del gioco che la scena ha chiesto e che non esistono ancora.
    pub fn report(&mut self) {
        for (side, men, [x, _, z], orders) in self.game.world.roll_call() {
            println!("plotone del giocatore {side}: {men} uomini a {x:.0},{z:.0}, {orders} ordini");
        }
        let ([food, wood, ore], sites) = self.game.world.larders();
        println!("scorte: {food:.0} cibo, {wood:.0} legno, {ore:.0} minerale");
        let [idle, farm, chop, mine, build, breed] = self.game.world.workforce();
        println!(
            "mestieri: {idle} liberi, {farm} contadini, {chop} taglialegna, {mine} minatori, \
             {build} costruttori, {breed} genitori"
        );
        for (kind, [x, _, z], built) in sites {
            println!("cantiere {kind} a {x:.0},{z:.0}: {:.0}%", built * 100.0);
        }
        for (side, [x, _, z], orders) in self.game.world.batteries() {
            println!("catapulta del giocatore {side} a {x:.0},{z:.0}, {orders} ordini");
        }
        for (town, side, people, [done, sites]) in self.game.world.towns() {
            println!("città {town} del giocatore {side}: {people} abitanti, {done} edifici, {sites} cantieri");
        }
        let running: Vec<String> = self
            .game
            .vm
            .tasks()
            .iter()
            .map(|t| format!("{}:{}", t.script.name, self.game.vm.line(t)))
            .collect();
        println!("in corso: {}", running.join(", "));
        let mut missing: Vec<_> = self.game.world.missing.iter().collect();
        missing.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
        for (id, count) in missing {
            println!("  manca {} (x{count})", native(*id).map_or("?", |n| n.name));
        }
    }
}
