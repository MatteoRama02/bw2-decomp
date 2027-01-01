//! Stato del gioco visto dagli script: telecamera, dissolvenze, timer, oggetti e dialoghi.
//!
//! I nomi delle funzioni sono documentati, il loro comportamento no: qui è ricostruito da
//! come le usano gli script. Quelle non ancora realizzate restituiscono zero e finiscono in
//! [`World::missing`], così si vede sempre cosa manca.

mod advisor;
mod army;
pub mod battle;
mod building;
mod camera;
mod creature;
mod fire;
mod fixture;
mod hand;
mod migration;
mod objectives;
pub mod siege;
pub mod sky;
mod sound;
mod steer;
mod tame;
mod thing;
pub mod toolbar;
mod town;
pub mod walls;

pub use advisor::{Act as AdvisorAct, Advisor, Advisors, Aim};
use bw2_script::{
    native,
    vm::{Fault, Host, Stack, Value, Vm, TURNS_PER_SECOND},
    Program, VARIABLE,
};
pub use camera::{progress, Vec3, View, DEFAULT_LENS};
use camera::{Glide, Path};
pub use creature::Creature;
pub use fixture::{Fixture, Placed};
pub use hand::{Hand, Pick};
pub use objectives::{Entry, Objectives};
pub use sound::Sound;
use sound::Sounds;
use std::collections::{BTreeMap, HashMap, HashSet};
pub use steer::{Freedom, Motion, Steering, Take, ACT, MOVE, TURN};
pub use tame::{Baggage, Tether};
use thing::Act;
pub use thing::{ClipInfo, Effect, Thing, ENGINE};

/// Quanto si sposta l'inquadratura per ogni unità di forza, rispetto alla distanza.
const SHAKE: f32 = 0.001;

fn distance(a: Vec3, b: Vec3) -> f32 {
    let square: f32 = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum();
    square.sqrt()
}

/// Tipo dei valori che indicano un oggetto.
const OBJECT: u32 = 4;

pub struct World {
    eye: Glide<3>,
    focus: Glide<3>,
    lens: Glide<1>,
    roll: Glide<1>,
    path: Path,
    /// Colore e opacità della dissolvenza.
    fade: Glide<4>,
    pub widescreen: bool,
    /// Uno script tiene la telecamera.
    pub camera_taken: bool,
    /// La telecamera è dello script, ma la mano resta a chi gioca.
    pub camera_shared: bool,
    dialogue_taken: bool,
    pub sounds: Sounds,
    pub advisors: Advisors,
    clock: f32,
    /// Orologio di oggetti e personaggi, che può rallentare.
    motion: f32,
    speed: f32,
    pub sky: sky::Sky,
    shake: f32,
    stored: Option<(Vec3, Vec3)>,
    /// Valori che gli script conservano fra un'isola e l'altra.
    persistent: HashMap<String, Value>,
    /// Livello dell'acqua.
    pub water: f32,
    things: BTreeMap<u32, Thing>,
    /// Oggetti dell'isola che nessuno script ha ancora cercato.
    pub fixtures: Vec<Fixture>,
    pub walls: walls::Walls,
    taken: Vec<Placed>,
    /// Icone sopra gli oggetti: numero dell'icona e oggetto.
    icons: BTreeMap<u32, u32>,
    pub hand: Hand,
    /// Città di chi gioca.
    pub player_town: Option<u32>,
    /// Legno, minerale e maestosità di ogni edificio, dalle tabelle del gioco.
    pub costs: HashMap<u32, [f32; 3]>,
    /// Edifici previsti dalla mappa, con il loro gruppo: aspettano che uno script li voglia.
    pub plans: Vec<(u32, Fixture)>,
    /// Città che sono solo un piccolo insediamento.
    pub settlements: HashSet<u32>,
    /// Giacimenti: posto e minerale rimasto, o niente se sono senza fondo.
    pub lodes: Vec<([f32; 2], Option<f32>)>,
    /// Abitanti oltre i quali in una città non nasce più nessuno.
    crowds: HashMap<u32, usize>,
    pub toolbar: toolbar::Toolbar,
    migrations: migration::Migrations,
    army: army::Army,
    siege: siege::Siege,
    /// Catapulte, per livello.
    pub catapults: Vec<siege::Catapult>,
    /// Giocatore a cui appartiene ogni città; quelle neutrali non ci sono.
    pub owners: HashMap<u32, u32>,
    /// Popolo di ogni città.
    pub tribes: HashMap<u32, u32>,
    /// Tipi di soldato, come li numerano gli script.
    pub soldiers: Vec<battle::Soldier>,
    /// Unico edificio che gli script lasciano prendere dal Centro città.
    pub(crate) menu: Option<u32>,
    /// Lavori che gli script hanno vietato, per città.
    pub(crate) shift: Option<town::Shift>,
    pub(crate) fire: fire::Fire,
    pub(crate) jobs_off: std::collections::BTreeSet<(u32, u32)>,
    pub steering: Steering,
    /// Dimostrazioni della mano, per nome in minuscolo.
    pub demos: HashMap<String, Vec<Take>>,
    pub objectives: Objectives,
    /// Gli script possono nascondere l'elenco, o mostrarlo anche nelle scene.
    pub(crate) objectives_shown: bool,
    pub(crate) objectives_in_scenes: bool,
    /// Tributi guadagnati, e se vanno mostrati.
    pub tribute: f32,
    pub tribute_shown: bool,
    /// Istante di scadenza e istante di avvio.
    timers: BTreeMap<u32, (f32, f32)>,
    /// Animazioni note, per nome in minuscolo.
    pub clips: HashMap<String, ClipInfo>,
    /// Animazioni delle creature, nell'ordine in cui gli script le indicano.
    pub moves: Vec<String>,
    /// Creatura di chi gioca e la sua specie.
    pet: Option<u32>,
    species: u32,
    /// Creatura messa da parte per la prossima isola, con la sua specie.
    saved: Option<(u32, Creature)>,
    /// Mappa che gli script hanno chiesto di caricare.
    pub next_map: Option<String>,
    /// Quota del terreno, per chi cammina.
    pub ground: Option<Box<dyn Fn(f32, f32) -> f32>>,
    /// Testi del programma, indicati per posizione.
    strings: Vec<u8>,
    /// Oggetto seguito dalla telecamera e distanza da esso.
    eye_follow: Option<(u32, Glide<3>)>,
    focus_follow: Option<(u32, Glide<3>)>,
    next_id: u32,
    random: u32,
    /// Chiamate a funzioni non ancora realizzate.
    pub missing: BTreeMap<u32, u32>,
}

impl World {
    pub fn new(eye: Vec3, focus: Vec3) -> Self {
        Self {
            eye: Glide::still(eye),
            focus: Glide::still(focus),
            lens: Glide::still([DEFAULT_LENS]),
            roll: Glide::still([0.0]),
            path: Path::default(),
            fade: Glide::still([0.0; 4]),
            widescreen: false,
            camera_taken: false,
            camera_shared: false,
            dialogue_taken: false,
            sounds: Sounds::default(),
            advisors: Advisors::default(),
            clock: 0.0,
            motion: 0.0,
            speed: 1.0,
            sky: Default::default(),
            shake: 0.0,
            stored: None,
            persistent: HashMap::new(),
            water: f32::MIN,
            things: BTreeMap::new(),
            fixtures: Vec::new(),
            walls: walls::Walls::default(),
            taken: Vec::new(),
            icons: BTreeMap::new(),
            hand: Hand::default(),
            player_town: None,
            costs: HashMap::new(),
            plans: Vec::new(),
            settlements: HashSet::new(),
            lodes: Vec::new(),
            crowds: HashMap::new(),
            toolbar: Default::default(),
            migrations: Default::default(),
            army: Default::default(),
            siege: Default::default(),
            catapults: Vec::new(),
            owners: HashMap::new(),
            tribes: HashMap::new(),
            soldiers: Vec::new(),
            menu: None,
            shift: None,
            fire: Default::default(),
            jobs_off: Default::default(),
            steering: Steering::default(),
            demos: HashMap::new(),
            objectives: Objectives::default(),
            objectives_shown: true,
            objectives_in_scenes: false,
            tribute: 0.0,
            tribute_shown: false,
            timers: BTreeMap::new(),
            clips: HashMap::new(),
            moves: Vec::new(),
            pet: None,
            species: 0,
            saved: None,
            next_map: None,
            ground: None,
            strings: Vec::new(),
            eye_follow: None,
            focus_follow: None,
            next_id: 1,
            random: 0x9e37_79b9,
            missing: BTreeMap::new(),
        }
    }

    pub fn view(&self) -> View {
        let (eye, mut focus) = (self.eye.value(), self.focus.value());
        if self.shake > 0.0 {
            // Due oscillazioni di ritmo diverso, proporzionate alla distanza inquadrata.
            let reach = self.shake * SHAKE * distance(eye, focus);
            focus[0] += (self.clock * 41.0).sin() * reach;
            focus[1] += (self.clock * 53.0).sin() * reach;
        }
        View {
            eye,
            focus,
            lens: self.lens.value()[0],
            roll: self.roll.value()[0],
        }
    }

    /// Riporta agli script la telecamera mossa da chi gioca.
    pub fn look(&mut self, eye: Vec3, focus: Vec3) {
        self.eye = Glide::still(eye);
        self.focus = Glide::still(focus);
    }

    pub fn fade(&self) -> [f32; 4] {
        self.fade.value()
    }
    /// Punti sopra cui mostrare un'icona.
    pub fn icons(&self) -> impl Iterator<Item = Vec3> + '_ {
        let things = self.icons.values().filter_map(|t| self.things.get(t));
        things.filter(|t| !t.limbo).map(|t| t.position)
    }

    /// Elenco degli obiettivi, vuoto quando non va mostrato.
    pub fn visible_objectives(&self) -> Vec<Entry> {
        if !self.objectives_shown || (self.widescreen && !self.objectives_in_scenes) {
            return Vec::new();
        }
        self.objectives.entries()
    }

    /// Secondi trascorsi per oggetti e personaggi.
    pub fn motion(&self) -> f32 {
        self.motion
    }

    pub fn things(&self) -> &BTreeMap<u32, Thing> {
        &self.things
    }

    pub fn advance(&mut self, dt: f32) {
        self.clock += dt;
        self.sounds.advance(dt);
        self.sky.advance(dt);
        self.motion += dt * self.speed;
        for t in self.things.values_mut() {
            t.advance(dt * self.speed, &self.clips, self.ground.as_deref());
        }
        self.work();
        self.gather(dt);
        self.toil();
        self.construct(dt);
        self.travel(dt);
        self.drill(dt);
        self.besiege(dt);
        self.burn(dt);
        self.swing();
        self.move_effects();
        self.detach();
        self.fade.advance(dt);
        self.lens.advance(dt);
        self.roll.advance(dt);
        if let Some((eye, focus)) = self.path.advance(dt) {
            self.look(eye, focus);
        } else {
            self.eye.advance(dt);
            self.focus.advance(dt);
        }
        self.follow(dt);
        self.demonstrate(dt);
    }

    /// Porta la telecamera sugli oggetti che segue, se esistono ancora.
    fn follow(&mut self, dt: f32) {
        for (follow, target) in [
            (&mut self.eye_follow, &mut self.eye),
            (&mut self.focus_follow, &mut self.focus),
        ] {
            let Some((id, offset)) = follow else { continue };
            offset.advance(dt);
            if let Some(t) = self.things.get(id) {
                let o = offset.value();
                *target = Glide::still(std::array::from_fn(|i| t.position[i] + o[i]));
            }
        }
    }

    /// Gli effetti seguono l'oggetto a cui sono attaccati e finiscono con lui o a tempo scaduto.
    fn move_effects(&mut self) {
        let attached = |(id, t): (&u32, &Thing)| {
            let e = t.effect.as_ref()?;
            let over = e.ends.is_some_and(|end| end <= self.clock);
            let host = e.host.map(|h| self.things.get(&h).map(|h| h.position));
            let place = if over {
                None
            } else {
                host.unwrap_or(Some(t.position))
            };
            Some((*id, place))
        };
        let places: Vec<_> = self.things.iter().filter_map(attached).collect();
        for (id, place) in places {
            match (place, self.things.get_mut(&id)) {
                (Some(p), Some(t)) => t.position = p,
                _ => self.remove(id),
            }
        }
    }

    /// Secondi dall'inizio, a cui si riferiscono gli istanti delle scene.
    pub fn now(&self) -> f32 {
        self.clock
    }

    fn new_id(&mut self) -> Value {
        self.next_id += 1;
        Value {
            bits: self.next_id - 1,
            kind: OBJECT,
        }
    }

    fn text(&self, at: u32) -> String {
        let bytes = self.strings.get(at as usize..).unwrap_or_default();
        bytes
            .iter()
            .take_while(|&&b| b != 0)
            .map(|&b| (b as char).to_ascii_lowercase())
            .collect()
    }

    fn position(&self, id: u32) -> Vec3 {
        self.things.get(&id).map_or([0.0; 3], |t| t.position)
    }

    /// Un intero fra i due estremi, compresi: gli script lo confrontano con valori esatti.
    fn random(&mut self, low: f32, high: f32) -> f32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        let part = (self.random >> 8) as f32 / (1 << 24) as f32;
        (low + ((high - low + 1.0) * part).floor()).min(high)
    }

    /// Una funzione sconosciuta tiene comunque in ordine la pila.
    fn skip(&mut self, id: u32, s: &mut Stack) {
        *self.missing.entry(id).or_default() += 1;
        let (pops, pushes) = match native(id) {
            Some(n) if n.pops != VARIABLE => (n.pops, n.pushes),
            _ => (0, 0),
        };
        (0..pops).for_each(|_| {
            s.pop();
        });
        (0..pushes).for_each(|_| s.push(Value::ZERO));
    }
}

impl Host for World {
    fn call(&mut self, id: u32, s: &mut Stack) {
        let Some(n) = native(id) else {
            return self.skip(id, s);
        };
        let number = |s: &mut Stack| s.pop().as_f32();
        // Un nuovo ordine alla telecamera interrompe l'inseguimento.
        let both = n.name.ends_with("CAMERA_POS_FOC_LENS")
            || matches!(
                n.name,
                "PLAY_CAMERA_PATH" | "END_CAMERA_CONTROL" | "END_INTERACTIVE_CAMERA_CONTROL"
            );
        if both
            || n.name.starts_with("SET_CAMERA_POSITION")
            || n.name.starts_with("MOVE_CAMERA_POSITION")
        {
            self.eye_follow = None;
        }
        if both || n.name.starts_with("SET_CAMERA_FOCUS") || n.name.starts_with("MOVE_CAMERA_FOCUS")
        {
            self.focus_follow = None;
        }
        match n.name {
            "SET_CAMERA_POSITION" => self.eye = Glide::still(s.pop_vector()),
            "SET_CAMERA_FOCUS" => self.focus = Glide::still(s.pop_vector()),
            "MOVE_CAMERA_POSITION" | "MOVE_CAMERA_FOCUS" => {
                let (time, to) = (number(s), s.pop_vector());
                let target = if n.name == "MOVE_CAMERA_FOCUS" {
                    &mut self.focus
                } else {
                    &mut self.eye
                };
                target.go(to, time, (0.0, 0.0));
            }
            "MOVE_CAMERA_POSITION_WITH_EASEIN_EASEOUT"
            | "MOVE_CAMERA_FOCUS_WITH_EASEIN_EASEOUT" => {
                let (ease_out, ease_in, time) = (number(s), number(s), number(s));
                let to = s.pop_vector();
                let focus = n.name == "MOVE_CAMERA_FOCUS_WITH_EASEIN_EASEOUT";
                let target = if focus {
                    &mut self.focus
                } else {
                    &mut self.eye
                };
                target.go(to, time, (ease_in, ease_out));
            }
            "SET_CAMERA_LENS" => self.lens = Glide::still([number(s)]),
            "MOVE_CAMERA_LENS" | "SET_CAMERA_ROLL" => {
                let (time, to) = (number(s), number(s));
                let target = if n.name == "SET_CAMERA_ROLL" {
                    &mut self.roll
                } else {
                    &mut self.lens
                };
                target.go([to], time, (0.0, 0.0));
            }
            "SET_CAMERA_POS_FOC_LENS" | "MOVE_CAMERA_POS_FOC_LENS" => {
                let time = if n.pops == 8 { number(s) } else { 0.0 };
                let lens = number(s);
                let (focus, eye) = (s.pop_vector(), s.pop_vector());
                self.eye.go(eye, time, (0.0, 0.0));
                self.focus.go(focus, time, (0.0, 0.0));
                self.lens.go([lens], time, (0.0, 0.0));
            }
            "QUEUE_CAMERA_MOVE" => {
                let time = number(s);
                let (focus, eye) = (s.pop_vector(), s.pop_vector());
                self.path.queue(eye, focus, time);
            }
            "PLAY_CAMERA_PATH" => {
                // Il terzo valore sceglie il metodo di interpolazione, qui sempre lo stesso.
                let (_method, ease_out, ease_in) = (s.pop(), number(s), number(s));
                let v = self.view();
                self.path.play(v.eye, v.focus, ease_in, ease_out);
            }
            "RESET_CAMERA_PATH" => self.path = Path::default(),
            "GET_CAMERA_POSITION" => s.push_vector(self.eye.value()),
            "GET_CAMERA_FOCUS" => s.push_vector(self.focus.value()),
            "HAS_CAMERA_ARRIVED" => {
                let done = self.eye.done() && self.focus.done() && !self.path.playing();
                s.push(Value::bool(done));
            }
            "START_CAMERA_CONTROL" | "START_INTERACTIVE_CAMERA_CONTROL" => {
                let free = !std::mem::replace(&mut self.camera_taken, true);
                if free {
                    self.camera_shared = n.name == "START_INTERACTIVE_CAMERA_CONTROL";
                }
                s.push(Value::bool(free));
            }
            "END_CAMERA_CONTROL" | "END_INTERACTIVE_CAMERA_CONTROL" => {
                (self.camera_taken, self.camera_shared) = (false, false);
                self.path = Path::default();
            }
            "SET_WIDESCREEN" => self.widescreen = s.pop().bits != 0,
            "SET_FADE" => {
                let (time, b, g, r) = (number(s), number(s), number(s), number(s));
                self.fade
                    .go([r / 255.0, g / 255.0, b / 255.0, 1.0], time, (0.0, 0.0));
            }
            "SET_FADE_IN" => {
                let time = number(s);
                let [r, g, b, _] = self.fade.value();
                self.fade.go([r, g, b, 0.0], time, (0.0, 0.0));
            }
            "FADE_FINISHED" => s.push(Value::bool(self.fade.done())),
            "START_DIALOGUE" => {
                s.pop();
                s.push(Value::bool(!std::mem::replace(
                    &mut self.dialogue_taken,
                    true,
                )));
            }
            "END_DIALOGUE" => {
                self.dialogue_taken = false;
                (1..=2).for_each(|n| self.advisors.leave(n));
            }
            "RUN_TEXT" => {
                let (_flag, _who, _mode) = (s.pop(), s.pop(), s.pop());
                let line = s.pop().bits as usize;
                s.pop();
                self.sounds.say(line);
            }
            "TEXT_READ" => s.push(Value::bool(!self.sounds.speaking())),
            "GAME_CLEAR_DIALOGUE" => self.sounds.hush(),
            "START_MUSIC" => {
                let (_c, _b, _a, loops) = (s.pop(), s.pop(), s.pop(), number(s));
                let name = self.text(s.pop().bits);
                let looped = loops < 0.0;
                self.sounds.queue.push(Sound::Music { name, looped });
            }
            "STOP_MUSIC" => {
                let fade = number(s).max(0.0);
                self.sounds.queue.push(Sound::StopMusic { fade });
            }
            "PLAY_STRING_SOUND_EFFECT" | "GAME_PLAY_SAY_SOUND_EFFECT" => {
                let (pitch, loops, _volume) = (number(s), number(s), number(s));
                let distance = if n.name == "GAME_PLAY_SAY_SOUND_EFFECT" {
                    let (at, eye) = (s.pop_vector(), self.eye.value());
                    distance(at, eye)
                } else {
                    0.0
                };
                let name = self.text(s.pop().bits);
                // -1 ripete senza fine, -2 lascia decidere al suono.
                // Un valore negativo lascia l'intonazione com'è.
                let pitch = if pitch > 0.0 { pitch } else { 1.0 };
                self.sounds.effect(name, distance, loops == -1.0, pitch);
            }
            "STOP_SOUND_EFFECT" => {
                let name = self.text(s.pop().bits);
                self.sounds.stop(name);
            }
            "SAY_SOUND_EFFECT_PLAYING" => {
                let name = self.text(s.pop().bits);
                s.push(Value::bool(self.sounds.playing(&name)));
            }
            "CREATE" => {
                let position = s.pop_vector();
                let (mut sub_kind, kind) = (s.pop().bits, s.pop().bits);
                let id = self.new_id();
                let beast = creature::is_creature(kind);
                if beast && sub_kind == creature::CHOSEN {
                    sub_kind = self.species;
                }
                let mut thing = Thing::new(kind, sub_kind, position);
                thing.creature = beast.then(|| Creature::new(sub_kind, &self.clips));
                if let Some(ground) = &self.ground {
                    thing.settle(ground(position[0], position[2]));
                }
                thing.scripted = true;
                self.things.insert(id.bits, thing);
                s.push(id);
            }
            "THING_VALID" => {
                let id = s.pop().bits;
                s.push(Value::bool(self.things.contains_key(&id)));
            }
            "OBJECT_DELETE" => {
                s.pop();
                s.pop();
                let id = s.pop().bits;
                self.dismiss(id);
                self.remove(id);
            }
            "GET_POSITION" => {
                let id = s.pop().bits;
                s.push_vector(self.position(id));
            }
            "SET_POSITION" => {
                let to = s.pop_vector();
                let id = s.pop().bits;
                let from = self.position(id);
                let shift: Vec3 = std::array::from_fn(|i| to[i] - from[i]);
                for man in self.members(id) {
                    let at = self.position(man);
                    let at = self.on_ground(std::array::from_fn(|i| at[i] + shift[i]));
                    if let Some(t) = self.things.get_mut(&man) {
                        (t.position, t.walk) = (at, None);
                    }
                }
                if let Some(t) = self.things.get_mut(&id) {
                    t.position = to;
                    t.walk = None;
                }
            }
            "GET_PROPERTY" => {
                let (thing, property) = (s.pop().bits, s.pop().bits);
                let given = |t: &Thing| t.properties.contains_key(&property);
                let value = match self.things.get(&thing) {
                    Some(_) if property == thing::IN_HAND => {
                        Value::bool([self.hand.held, self.army.banner].contains(&Some(thing)))
                    }
                    Some(t) if property == thing::IN_WATER => {
                        let free = !t.carried && !t.limbo;
                        Value::bool(free && t.position[1] < self.water)
                    }
                    Some(t) if property == thing::OWNER && !given(t) => {
                        Value::float(self.owner(thing).unwrap_or(0.0))
                    }
                    Some(t) => t.property(property),
                    None => Value::ZERO,
                };
                s.push(value);
            }
            "SET_PROPERTY" => {
                let (value, thing, property) = (s.pop(), s.pop().bits, s.pop().bits);
                if let Some(t) = self.things.get_mut(&thing) {
                    let ground = self.ground.as_ref();
                    let ground = ground.map(|g| g(t.position[0], t.position[2]));
                    t.set_property(property, value, ground);
                }
                if property == thing::OWNER {
                    self.hand_over(thing, value.as_f32() as u32);
                }
            }
            "GET_DISTANCE" => {
                // Conta solo la distanza in pianta: in `HT_Panning_LeftRight` la telecamera deve
                // arrivare a meno di 19,6 da frecce posate a terra, ma vola 20 più in alto.
                let (a, b) = (s.pop_vector(), s.pop_vector());
                s.push(Value::float((a[0] - b[0]).hypot(a[2] - b[2])));
            }
            "THING_PLAY_ANIM_STRING" => {
                let (_blend, _flag, loops) = (number(s), s.pop(), number(s));
                let (thing, name) = (s.pop().bits, s.pop().bits);
                let (clip, time) = (self.text(name), 0.0);
                if let Some(t) = self.things.get_mut(&thing) {
                    t.act = Some(Act { clip, time, loops });
                }
            }
            "OVERRIDE_MESH_WITH_STRING" => {
                let (name, thing) = (s.pop().bits, s.pop().bits);
                let path = self.text(name);
                let file = path.rsplit('\\').next().unwrap_or_default();
                let mesh = file.strip_suffix(".bwm").unwrap_or(file).to_owned();
                if let Some(t) = self.things.get_mut(&thing) {
                    t.mesh = Some(mesh);
                }
            }
            "SET_POSITION_FOLLOW" | "SET_FOCUS_FOLLOW" => {
                let offset = Glide::still(s.pop_vector());
                let follow = Some((s.pop().bits, offset));
                if n.name == "SET_POSITION_FOLLOW" {
                    self.eye_follow = follow;
                } else {
                    self.focus_follow = follow;
                }
                self.follow(0.0);
            }
            "MOVE_POSITION_FOLLOW_OFFSET" | "MOVE_FOCUS_FOLLOW_OFFSET" => {
                let (seconds, to) = (number(s), s.pop_vector());
                let follow = if n.name == "MOVE_POSITION_FOLLOW_OFFSET" {
                    &mut self.eye_follow
                } else {
                    &mut self.focus_follow
                };
                if let Some((_, offset)) = follow {
                    offset.go(to, seconds, (0.0, 0.0));
                }
            }
            "SET_FOCUS" | "SNAP_CREATURE_FOCUS" => {
                let to = s.pop_vector();
                if let Some(t) = self.things.get_mut(&s.pop().bits) {
                    let before = t.facing;
                    t.face(to);
                    // Una creatura si gira poco alla volta, se lo script non ha fretta.
                    if let Some(c) = &mut t.creature {
                        c.toward = (n.name == "SET_FOCUS")
                            .then(|| std::mem::replace(&mut t.facing, before));
                    }
                }
            }
            "RELEASE_OBJECT_FOCUS" => {
                let creature = self.things.get_mut(&s.pop().bits);
                if let Some(c) = creature.and_then(|t| t.creature.as_mut()) {
                    c.toward = None;
                }
            }
            "THING_PLAY_ANIM" => {
                // L'ultimo valore è la durata del passaggio dall'animazione precedente.
                let (_blend, loops) = (number(s), number(s));
                let (thing, number) = (s.pop().bits, s.pop().bits);
                let name = self.moves.get(number as usize);
                if let Some(t) = self.things.get_mut(&thing) {
                    let model = t.creature.as_ref().map(|c| c.model);
                    let clip = model.zip(name).map(|(m, name)| format!("{m}/{name}"));
                    if let Some(c) = &mut t.creature {
                        c.task = None;
                    }
                    // Non tutte le specie hanno tutte le animazioni.
                    let clip = clip.filter(|c| self.clips.contains_key(c));
                    t.act = clip.map(|clip| Act {
                        clip,
                        time: 0.0,
                        loops,
                    });
                }
            }
            "SET_CREATURE_VARIALBE_OVER_TIME" => {
                let (seconds, to, which) = (number(s), number(s), s.pop().bits);
                let thing = self.things.get_mut(&s.pop().bits);
                if let Some(c) = thing.and_then(|t| t.creature.as_mut()) {
                    c.change(which, to, seconds);
                }
            }
            "SET_CREATURE_ALWAYS_RUN" => {
                let thing = self.things.get_mut(&s.pop().bits);
                let runs = s.pop().bits != 0;
                if let Some(c) = thing.and_then(|t| t.creature.as_mut()) {
                    c.runs = runs;
                }
            }
            "CREATURE_FORCE_FINISH" => {
                let id = s.pop().bits;
                self.interrupt(id);
            }
            "CREATURE_SET_PLAYER" => {
                let (id, player) = (s.pop().bits, number(s));
                let species = self.things.get(&id).map(|t| t.sub_kind);
                if let (Some(species), true) = (species, player == 0.0) {
                    (self.pet, self.species) = (Some(id), species);
                }
            }
            "CALL_PLAYER_CREATURE" => {
                let pet = self.pet.filter(|_| number(s) == 0.0);
                let pet = pet.filter(|id| self.things.contains_key(id));
                s.push(Value {
                    bits: pet.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "IS_CREATURE_AVAILABLE" => {
                let species = s.pop().bits;
                s.push(Value::bool(creature::available(species)));
            }
            "MOVE_GAME_THING" => {
                // Il significato degli ultimi tre valori resta da capire.
                let (_flag, _mode, _radius) = (s.pop(), s.pop(), number(s));
                let to = s.pop_vector();
                let id = s.pop().bits;
                self.send(id, to);
                if let Some(t) = self.things.get_mut(&id) {
                    t.scripted = true;
                }
            }
            "RELEASE_FROM_SCRIPT" => {
                if let Some(t) = self.things.get_mut(&s.pop().bits) {
                    t.scripted = false;
                }
            }
            "FLOCK_ATTACH" => {
                s.pop();
                let (flock, member) = (s.pop(), s.pop().bits);
                // I gruppi che non sono città non esistono ancora.
                let platoon = self.number(flock.bits);
                let platoon = platoon.is_some_and(|town| self.enlist(member, town));
                if !platoon && !self.join(member, flock.bits) {
                    *self.missing.entry(id).or_default() += 1;
                }
                s.push(flock);
            }
            "ID_SIZE" => {
                let who = s.pop().bits;
                let size = self.population(who);
                let size = size
                    .or(self.is_engine(who).then_some(1))
                    .or(self.platoon(who).map(|p| p.men.len()));
                if size.is_none() {
                    *self.missing.entry(id).or_default() += 1;
                }
                s.push(Value::float(size.unwrap_or(0) as f32));
            }
            "SET_BUILD_MENU_OVERRIDE" => {
                let (on, kind, set) = (s.pop().bits, s.pop().bits, s.pop().bits);
                self.menu = (on != 0 && set != 0).then_some(kind);
                if on != 0 && !building::placeable(kind) {
                    *self.missing.entry(id).or_default() += 1;
                }
            }
            "GET_OBJECT_IN_HAND_PLACEABLE" => s.push(Value::bool(self.placeable())),
            "GET_INFLUENCE" => {
                let at = s.pop_vector();
                let (_, player) = (s.pop(), number(s));
                // Solo quella di chi gioca, senza sfumature.
                if player != 0.0 {
                    *self.missing.entry(id).or_default() += 1;
                }
                let here = if player == 0.0 {
                    self.influence(at)
                } else {
                    0.0
                };
                s.push(Value::float(here));
            }
            "GET_NUMBER_TYPES_IN_OBJECT" => {
                s.pop();
                s.pop();
                let (built, town) = (number(s), s.pop().bits);
                let (sub, kind) = (s.pop().bits, s.pop().bits);
                let count = self.number_in(kind, sub, town, built);
                s.push(Value::float(count as f32));
            }
            "CALL_BUILDING_RESOURCE_IN_TOWN" => {
                let (building, _resource) = (s.pop().bits, s.pop());
                s.push(Value {
                    bits: self.pile_of(building).unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "SEX_IS_MALE" => {
                let male = self.things.get(&s.pop().bits).is_some_and(|t| {
                    // Dei personaggi con un nome non si sa ancora.
                    if t.sub_kind >= 35 {
                        *self.missing.entry(id).or_default() += 1;
                    }
                    t.is_male()
                });
                s.push(Value::bool(male));
            }
            "GET_RANDOM_HOME" => {
                s.pop();
                s.pop();
                let (built, town) = (number(s), s.pop().bits);
                s.push(Value {
                    bits: self.home(town, built >= 1.0).unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "SET_TOWN_JOB_AVAILABILITY" => {
                let (job, town, free) = (s.pop().bits, s.pop().bits, s.pop().bits != 0);
                if let Some(town) = self.things.get(&town).and_then(|t| t.town) {
                    if free {
                        self.jobs_off.remove(&(town, job));
                    } else {
                        self.jobs_off.insert((town, job));
                    }
                }
            }
            "GET_DISCIPLE_TYPE" => {
                let trade = self.trade_of(s.pop().bits);
                s.push(Value::int(trade as i32));
            }
            "GET_DISCIPLE_COUNT_IN_TOWN" => {
                let (town, trade) = (s.pop().bits, s.pop().bits);
                s.push(Value::float(self.disciples(trade, town) as f32));
            }
            "CALL_ADULT_NEAR" => {
                // Il penultimo numero è il mestiere che l'adulto non deve già avere; gli altri
                // due sono sempre zero.
                s.pop();
                let busy = s.pop().bits;
                s.pop();
                let (reach, at) = (number(s), s.pop_vector());
                s.push(Value {
                    bits: self.adult_near(at, reach, busy).unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "PLAYED" | "HAS_CREATURE_FINISHED_SCRIPT_ACTION" => {
                let id = s.pop().bits;
                let busy = self.things.get(&id).is_some_and(Thing::busy);
                s.push(Value::bool(!busy));
            }
            "RANDOM" => {
                let (high, low) = (number(s), number(s));
                let v = self.random(low, high);
                s.push(Value::float(v));
            }
            "CREATE_TIMER" => {
                let time = number(s);
                let id = self.new_id();
                self.timers.insert(id.bits, (self.clock + time, self.clock));
                s.push(id);
            }
            "SET_TIMER_TIME" => {
                let time = number(s);
                self.timers
                    .insert(s.pop().bits, (self.clock + time, self.clock));
            }
            "GET_TIMER_TIME_REMAINING" | "GET_TIMER_TIME_SINCE_SET" => {
                let now = self.clock;
                let (end, start) = self
                    .timers
                    .get(&s.pop().bits)
                    .copied()
                    .unwrap_or((now, now));
                let since = n.name == "GET_TIMER_TIME_SINCE_SET";
                s.push(Value::float(if since {
                    now - start
                } else {
                    (end - now).max(0.0)
                }));
            }
            "GET_WORLD_POSITION" => {
                let offset = s.pop_vector();
                let thing = self.things.get(&s.pop().bits);
                s.push_vector(thing.map_or(offset, |t| t.place(offset)));
            }
            "GET_TARGET_RELATIVE_POS" => {
                let (angle, reach) = (number(s).to_radians(), number(s));
                let (to, from) = (s.pop_vector(), s.pop_vector());
                let length = distance(from, to);
                // Due punti uguali non danno una direzione: ne serve una qualunque.
                let [x, y, z] = if length > 1e-3 {
                    std::array::from_fn(|i| (to[i] - from[i]) / length * reach)
                } else {
                    [0.0, 0.0, -reach]
                };
                let (sin, cos) = angle.sin_cos();
                s.push_vector([
                    from[0] + x * cos - z * sin,
                    from[1] + y,
                    from[2] + x * sin + z * cos,
                ]);
            }
            "GET_FOCUS_POSITION" => {
                let thing = self.things.get(&s.pop().bits);
                s.push_vector(thing.map_or([0.0; 3], |t| t.place([0.0, 0.0, -1.0])));
            }
            "IS_POSITIONS_ON_THE_SAME_SIDE_OF_THE_LINE" => {
                let (end, start) = (s.pop_vector(), s.pop_vector());
                let (b, a) = (s.pop_vector(), s.pop_vector());
                let side = |p: Vec3| {
                    (end[0] - start[0]) * (p[2] - start[2])
                        - (end[2] - start[2]) * (p[0] - start[0])
                };
                s.push(Value::bool(side(a) * side(b) > 0.0));
            }
            "GET_LAND_HEIGHT" => {
                let [x, y, z] = s.pop_vector();
                s.push(Value::float(self.ground.as_ref().map_or(y, |g| g(x, z))));
            }
            "POSSITION_UNDER_WATER" => {
                let under = s.pop_vector()[1] < self.water;
                s.push(Value::bool(under));
            }
            "POS_FIELD_OF_VIEW" => {
                let (p, v) = (s.pop_vector(), self.view());
                let (reach, depth) = (distance(p, v.eye), distance(v.focus, v.eye));
                let dot: f32 = (0..3)
                    .map(|i| (p[i] - v.eye[i]) * (v.focus[i] - v.eye[i]))
                    .sum();
                let limit = (v.lens / 2.0).to_radians().cos() * reach * depth;
                s.push(Value::bool(dot > limit));
            }
            "GAME_TYPE" | "GAME_SUB_TYPE" => {
                let thing = self.things.get(&s.pop().bits);
                let kind = thing.map_or(0, |t| match n.name {
                    "GAME_TYPE" => t.kind,
                    _ => t.sub_kind,
                });
                s.push(Value::int(kind as i32));
            }
            "MOVE_OBJECT_TO_LIMBO" => {
                let id = s.pop().bits;
                for id in self.members(id).into_iter().chain([id]) {
                    if let Some(t) = self.things.get_mut(&id) {
                        t.limbo = true;
                    }
                }
            }
            "RELEASE_OBJECT_FROM_LIMBO" => {
                let (moved, to) = (s.pop().bits != 0, s.pop_vector());
                let id = s.pop().bits;
                for man in self.members(id) {
                    if let Some(t) = self.things.get_mut(&man) {
                        t.limbo = false;
                    }
                }
                if let Some(t) = self.things.get_mut(&id) {
                    t.limbo = false;
                    if moved {
                        t.position = to;
                    }
                }
            }
            "OVERRIDE_ANIMATION_STRING" => {
                let gait = Some(self.text(s.pop().bits));
                if let Some(t) = self.things.get_mut(&s.pop().bits) {
                    t.gait = gait;
                }
            }
            "CANCEL_ANIM_OVERRIDE" => {
                if let Some(t) = self.things.get_mut(&s.pop().bits) {
                    t.gait = None;
                }
            }
            "SET_OBJECT_ANIM_SPEED" | "RESET_OBJECT_ANIM_SPEED" => {
                let speed = if n.pops == 2 { number(s) } else { 1.0 };
                if let Some(t) = self.things.get_mut(&s.pop().bits) {
                    t.anim_speed = speed.max(0.0);
                }
            }
            "SET_DEFAULT_WALK_SPEED" => {
                if let Some(t) = self.things.get_mut(&s.pop().bits) {
                    t.forget_speed();
                }
            }
            "SET_VILLAGER_DEFAULT_SPEED" => {
                // Gli script usano solo 0, il passo, e 2, che per l'uso che ne fanno è la corsa.
                let (pace, who) = (s.pop().bits, s.pop().bits);
                if let Some(t) = self.things.get_mut(&who) {
                    t.forget_speed();
                    if pace != 0 {
                        let speed = Value::float(thing::RUN_SPEED / thing::TURNS);
                        t.set_property(thing::SPEED, speed, None);
                    }
                }
            }
            "IN_CREATURE_HAND" => {
                let (pet, who) = (s.pop().bits, s.pop().bits);
                s.push(Value::bool(who != 0 && self.held_by(pet) == Some(who)));
            }
            "VISUAL_EFFECT_POSITION_WITH_STRING" | "VISUAL_EFFECT_OBJECT_WITH_STRING" => {
                let on_object = n.name == "VISUAL_EFFECT_OBJECT_WITH_STRING";
                // Direzione e bersaglio servono ad altri tipi di effetto.
                let unused = if on_object { 1 } else { 6 };
                for _ in 0..unused {
                    s.pop();
                }
                let seconds = number(s);
                let (host, position) = if on_object {
                    let host = s.pop().bits;
                    (Some(host), self.position(host))
                } else {
                    (None, s.pop_vector())
                };
                let (scale, strength) = (number(s), number(s));
                let name = self.text(s.pop().bits);
                let mut thing = Thing::effect(&name, position, scale);
                if let Some(e) = &mut thing.effect {
                    e.strength = strength;
                    e.ends = (seconds >= 0.0).then_some(self.clock + seconds);
                    e.host = host;
                }
                let id = self.new_id();
                self.things.insert(id.bits, thing);
                s.push(id);
            }
            "STOP_PLAYING_VISUAL_EFFECT" => {
                let id = s.pop().bits;
                if self.things.get(&id).is_some_and(|t| t.effect.is_some()) {
                    self.remove(id);
                }
            }
            "VISUAL_EFFECT_POSITION" => {
                (0..6).for_each(|_| {
                    s.pop();
                });
                let (seconds, position) = (number(s), s.pop_vector());
                let Some(name) = thing::numbered_effect(s.pop().bits) else {
                    *self.missing.entry(id).or_default() += 1;
                    return s.push(Value::ZERO);
                };
                let mut thing = Thing::effect(name, position, 1.0);
                if let Some(e) = &mut thing.effect {
                    e.ends = (seconds >= 0.0).then_some(self.clock + seconds);
                }
                let id = self.new_id();
                self.things.insert(id.bits, thing);
                s.push(id);
            }
            "CALL_NEAR" => {
                // Con 1 alla fine non ridà ciò che ha già trovato: gli script lo usano in un
                // ciclo per riempire un elenco. Il valore prima è sempre zero.
                let fresh = s.pop().bits != 0;
                s.pop();
                let (reach, at) = (number(s), s.pop_vector());
                let (sub, kind) = (s.pop().bits, s.pop().bits);
                let id = self.call(kind, sub, at, reach, fresh);
                s.push(Value {
                    bits: id.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "CALL" => {
                // Come CALL_NEAR, ma il raggio non è indicato: questo è scelto a occhio.
                s.pop();
                let at = s.pop_vector();
                let (sub, kind) = (s.pop().bits, s.pop().bits);
                let id = self.call(kind, sub, at, 10.0, false);
                s.push(Value {
                    bits: id.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "GAME_THING_HIT_LAND" => {
                let thing = self.things.get(&s.pop().bits);
                s.push(Value::bool(thing.is_some_and(|t| t.hits.land)));
            }
            "GAME_THING_HIT_THING" => {
                let thing = self.things.get(&s.pop().bits);
                s.push(Value {
                    bits: thing.and_then(|t| t.hits.thing).unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "OBJECT_HAS_DAMAGE_CLEAVE" => {
                let thing = self.things.get(&s.pop().bits);
                s.push(Value::bool(thing.is_some_and(|t| t.damaged)));
            }
            "SET_ON_FIRE" => {
                // L'ultimo valore è sempre 1 e non si sa che cosa sia.
                s.pop();
                let (id, lit) = (s.pop().bits, s.pop().bits != 0);
                if lit {
                    self.ignite(id);
                } else {
                    self.douse(id);
                }
            }
            "IS_ON_FIRE" => {
                let thing = self.things.get(&s.pop().bits);
                s.push(Value::bool(thing.is_some_and(|t| t.blaze.is_some())));
            }
            "SET_SET_ON_FIRE" | "SET_HURT_BY_FIRE" => {
                let (id, can) = (s.pop().bits, s.pop().bits != 0);
                if let Some(t) = self.things.get_mut(&id) {
                    if n.name == "SET_SET_ON_FIRE" {
                        t.fireproof = !can;
                    } else {
                        t.unscathed = !can;
                    }
                }
            }
            "THROW_SPELL_HEADING" => {
                let (toward, from, spell) = (s.pop_vector(), s.pop_vector(), s.pop().bits);
                s.pop();
                // Gli script lanciano così soltanto il fuoco.
                let ball = (spell == fire::FIRE).then(|| self.fireball(from, toward));
                if ball.is_none() {
                    *self.missing.entry(id).or_default() += 1;
                }
                s.push(Value {
                    bits: ball.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "SET_LAVA_PUDDLE" => {
                // Scotta, ma non si vede ancora.
                *self.missing.entry(id).or_default() += 1;
                s.pop();
                let (size, at) = (number(s), s.pop_vector());
                self.puddle(at, size);
            }
            "IS_MIGRATING" => {
                let town = self.number(s.pop().bits);
                let to = town.and_then(|n| self.leaving(n).and(self.destination(n)));
                let to = to.and_then(|n| self.town(n));
                s.push(Value {
                    bits: to.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "GET_PLAYER_TOWN_TOTAL" => {
                let side = number(s) as u32;
                s.push(Value::float(self.towns_of(side).len() as f32));
            }
            "GET_PLAYER_IMPRESSIVENESS" => {
                // La formula vera non è nota.
                *self.missing.entry(id).or_default() += 1;
                let towns = self.towns_of(number(s) as u32).into_iter();
                s.push(Value::float(towns.map(|n| self.impressiveness(n)).sum()));
            }
            "SET_INDESTRUCTABLE" => {
                let id = s.pop().bits;
                let safe = s.pop().bits != 0;
                if let Some(t) = self.things.get_mut(&id) {
                    t.safe = safe;
                }
            }
            "SET_ALTERNATIVE_MESH" => {
                let id = s.pop().bits;
                let variant = s.pop().bits;
                if let Some(t) = self.things.get_mut(&id) {
                    t.variant = Some(variant);
                }
            }
            "PLAY_PAIRED_ANIM" => {
                let forever = s.pop().bits != 0;
                let (b, a) = (s.pop().bits, s.pop().bits);
                let pair = thing::paired(s.pop().bits);
                let place = self.things.get(&a).map(|t| (t.position, t.facing));
                let (Some(pair), Some((position, facing))) = (pair, place) else {
                    *self.missing.entry(id).or_default() += 1;
                    return;
                };
                // Le due animazioni sono fatte attorno allo stesso punto.
                for (who, clip) in [a, b].into_iter().zip(pair) {
                    if let Some(t) = self.things.get_mut(&who) {
                        (t.position, t.facing, t.walk) = (position, facing, None);
                        t.act = Some(thing::Act {
                            clip: clip.to_owned(),
                            time: 0.0,
                            loops: if forever { -1.0 } else { 1.0 },
                        });
                    }
                }
            }
            // Un consigliere è pronto quando nessuno sta parlando.
            "IS_SPIRIT_READY" => s.push(Value::bool(self.sounds.line().is_none())),
            "SPIRIT_EJECT" | "SPIRIT_APPEAR" => self.advisors.enter(s.pop().bits),
            "SPIRIT_HOME" | "SPIRIT_DISAPPEAR" => self.advisors.leave(s.pop().bits),
            "SPIRIT_POINT_POS" => {
                s.pop();
                let place = advisor::Aim::Place(s.pop_vector());
                self.advisors.point(s.pop().bits, place);
            }
            "SPIRIT_POINT_GAME_THING" => {
                s.pop();
                let thing = advisor::Aim::Thing(s.pop().bits);
                self.advisors.point(s.pop().bits, thing);
            }
            "STOP_POINTING" => self.advisors.stop_pointing(s.pop().bits),
            "FLY_SPIRIT" => {
                let (y, x) = (number(s), number(s));
                self.advisors.fly(s.pop().bits, [x, y]);
            }
            "PLAY_SPIRIT_ANIM" => {
                // L'ultimo valore è sempre 1.
                s.pop();
                let act = s.pop().bits as usize;
                let (y, x) = (number(s), number(s));
                let lines = self.advisors.play(s.pop().bits, act, [x, y], self.clock);
                let seconds = self.advisors.acts.get(act).map_or(0.0, |a| a.seconds);
                self.sounds.recite(&lines, seconds);
            }
            "SPIRIT_SPEAKS" => {
                let line = s.pop().bits as usize;
                let speaks = self.advisors.speaks(s.pop().bits, line);
                s.push(Value::bool(speaks));
            }
            "RESET_OBJECTIVE" => {
                self.objectives.reset(s.pop().bits);
                s.pop();
            }
            "GET_TOTAL_STATISTIC" => match s.pop().bits {
                54 => s.push(Value::float(self.hand.taps as f32)),
                314 => s.push(Value::float(self.army.dropped as f32)),
                341 => s.push(Value::float(self.sky.changes as f32)),
                number => {
                    let total = self.steering.total(number);
                    if total.is_none() {
                        *self.missing.entry(id).or_default() += 1;
                    }
                    s.push(Value::float(total.unwrap_or(0.0)));
                }
            },
            "GET_HAND_STATE" => {
                // 9 sembra la mano che tiene qualcosa: è l'unico valore che gli script usano.
                let holds = self.hand.held.is_some();
                s.push(Value::int(if holds { 9 } else { 0 }));
            }
            "GET_OBJECT_EP" => {
                // Il primo valore sceglie forse un altro ingresso: qui è sempre la porta.
                let id = s.pop().bits;
                s.pop();
                let door = self.things.get(&id).and_then(|t| t.door);
                s.push_vector(door.unwrap_or_else(|| self.position(id)));
            }
            "SET_FIELD_HEIGHT" => {
                let growth = number(s).clamp(0.0, 1.0);
                if let Some(t) = self.things.get_mut(&s.pop().bits) {
                    t.growth = growth;
                }
            }
            "ADD_RESOURCE" => {
                let (id, amount, kind) = (s.pop().bits, number(s), s.pop().bits);
                let id = self.larder(id);
                let thing = self.things.get_mut(&id);
                let added = thing.map_or(0.0, |t| t.store(kind, amount));
                s.push(Value::float(added));
            }
            "GET_RESOURCE" => {
                let (id, kind) = (s.pop().bits, s.pop().bits);
                let id = self.larder(id);
                let thing = self.things.get(&id);
                s.push(Value::float(thing.map_or(0.0, |t| t.stored(kind))));
            }
            "GET_TOTAL_RESOURCE" => {
                // Tutto quello che la città possiede sta nel Magazzino.
                let (kind, town) = (s.pop().bits, s.pop().bits);
                let storage = self.larder(town);
                let storage = self.things.get(&storage);
                s.push(Value::float(storage.map_or(0.0, |t| t.stored(kind))));
            }
            "SET_OBJECT_CARRYING" => {
                let tool = thing::tool(s.pop().bits);
                if let Some(t) = self.things.get_mut(&s.pop().bits) {
                    t.tool = tool;
                }
            }
            "SET_HEADING_AND_SPEED" => {
                (0..3).for_each(|_| {
                    s.pop();
                });
                let (speed, to) = (number(s), s.pop_vector());
                match self.things.get_mut(&s.pop().bits) {
                    // Un albero spinto non parte: cade.
                    Some(t) if t.kind == thing::TREE => {
                        t.face(to);
                        t.fall = Some(0.0);
                    }
                    Some(t) if t.body().is_some() => {
                        let way: Vec3 = std::array::from_fn(|i| to[i] - t.position[i]);
                        let long = way.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-3);
                        t.launch = Some(way.map(|v| v / long * speed));
                    }
                    _ => *self.missing.entry(id).or_default() += 1,
                }
            }
            "GET_NAV_STATE" => {
                let walking = self.things.get(&s.pop().bits);
                let walking = walking.is_some_and(|t| t.walk.is_some());
                s.push(Value::int(i32::from(walking)));
            }
            "STOP_OBJECT_MOVING" => {
                if let Some(t) = self.things.get_mut(&s.pop().bits) {
                    t.walk = None;
                }
            }
            "POSSITION_ON_LAND" => {
                let [x, y, z] = s.pop_vector();
                let ground = self.ground.as_ref().map_or(y, |g| g(x, z));
                s.push(Value::bool(ground > self.water));
            }
            "CREATE_WORLD_ICON" => {
                (0..3).for_each(|_| {
                    s.pop();
                });
                let (thing, _style) = (s.pop().bits, s.pop());
                let id = self.new_id();
                self.icons.insert(id.bits, thing);
                s.push(id);
            }
            "REMOVE_WORLD_ICON" => {
                self.icons.remove(&s.pop().bits);
            }
            "CREATE_HIGHLIGHT" => {
                // Gli ultimi due valori sono sempre -1.
                s.pop();
                s.pop();
                let position = s.pop_vector();
                let (_reminder, title) = (s.pop(), s.pop().bits as usize);
                let mut scroll = Thing::scroll(s.pop().bits, position);
                scroll.title = Some(title);
                let id = self.new_id();
                self.things.insert(id.bits, scroll);
                s.push(id);
            }
            "RESET_ALL_OBJECTIVES" => {
                s.pop();
                self.objectives.clear();
            }
            "SET_OBJECTIVE" => {
                // Il valore accanto al numero sembra un traguardo: non cambia ciò che si vede.
                s.pop();
                s.pop();
                self.objectives.show(s.pop().bits, true);
                s.pop();
            }
            "DISABLE_OBJECTIVE" => {
                self.objectives.show(s.pop().bits, false);
                s.pop();
            }
            "SET_OBJECTIVE_TEXT" => {
                let value = number(s);
                let line = s.pop().bits as usize;
                self.objectives.describe(s.pop().bits, line, value);
                s.pop();
            }
            "SET_OBJECTIVE_WITH_TONS_OF_PARAMETERS" => {
                // Come SET_OBJECTIVE, con testo e numero; degli altri undici valori (premi,
                // scadenze?) nessuno cambia ciò che si vede.
                (0..10).for_each(|_| {
                    s.pop();
                });
                let (value, line) = (number(s), s.pop().bits as usize);
                s.pop();
                let id = s.pop().bits;
                self.objectives.describe(id, line, value);
                self.objectives.progress(id, 0.0);
                self.objectives.show(id, true);
                s.pop();
            }
            "SET_OBJECTIVE_STATUS" => {
                // 2 è una sfida vinta; 1, 3 e 4 riguardano quelle fallite o rifiutate e non si
                // sa ancora che cosa mostrino.
                let (status, objective) = (s.pop().bits, s.pop().bits);
                s.pop();
                if status == 2 {
                    self.objectives.progress(objective, 1.0);
                } else {
                    *self.missing.entry(id).or_default() += 1;
                }
            }
            // La schermata con i risultati dell'isola non c'è ancora: si passa subito oltre.
            "PROCESS_LAND_END_OBJECTIVES" => *self.missing.entry(id).or_default() += 1,
            "LAND_END_OBJECTIVES_PROCESSED" => {
                *self.missing.entry(id).or_default() += 1;
                s.push(Value::bool(true));
            }
            "SET_OBJETIVE_CURRENT" => {
                let current = number(s);
                self.objectives.progress(s.pop().bits, current);
                s.pop();
            }
            "GET_TOWN_IMPRESSIVENESS" => {
                // La formula vera non è nota.
                *self.missing.entry(id).or_default() += 1;
                let town = self.number(s.pop().bits);
                s.push(Value::float(town.map_or(0.0, |n| self.impressiveness(n))));
            }
            "SET_THRESHOLD" => {
                let (gap, to, from) = (number(s), s.pop().bits, s.pop().bits);
                if let (Some(from), Some(to)) = (self.number(from), self.number(to)) {
                    self.migrations.thresholds.insert((from, to), gap);
                }
            }
            "SET_TOWN_CAN_MIGRATE_TO_ANY" => {
                let (town, free) = (self.number(s.pop().bits), s.pop().bits != 0);
                if let Some(town) = town {
                    if free {
                        self.migrations.free.insert(town);
                    } else {
                        self.migrations.free.remove(&town);
                    }
                }
            }
            "SET_PLAYER_SCRIPT_CONTROL_MIGRATION" => {
                // L'ultimo valore è il giocatore.
                s.pop();
                self.migrations.scripted = s.pop().bits != 0;
            }
            "START_MIGRATION" => {
                let (to, from) = (self.number(s.pop().bits), self.number(s.pop().bits));
                if let (Some(from), Some(to)) = (from, to) {
                    self.emigrate(from, to);
                }
            }
            "MIGRATION_IN_PROGRESS" => {
                let (to, from) = (self.number(s.pop().bits), self.number(s.pop().bits));
                let flag = from.zip(to).and_then(|(a, b)| self.migration(a, b));
                s.push(Value {
                    bits: flag.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "DECLINE_MIGRATION" => {
                let flag = s.pop().bits;
                if s.pop().bits != 0 {
                    self.turn_away(flag);
                }
            }
            "GET_TOWN_MIGRATING" => {
                let town = self.number(s.pop().bits);
                let to = town.and_then(|n| self.destination(n));
                let to = to.and_then(|n| self.town(n));
                s.push(Value {
                    bits: to.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "GET_DEFAULT_PLATOON_SIZE" => {
                // Dipende dal tipo di soldato; la fanteria è l'unico che c'è.
                *self.missing.entry(id).or_default() += 1;
                s.pop();
                s.push(Value::float(army::MEN as f32));
            }
            "GET_AMOUNT_OF_RESOURCE_FOR_PLATOON" => {
                *self.missing.entry(id).or_default() += 1;
                let (men, _kind, resource) = (number(s), s.pop(), s.pop().bits);
                let each = if resource == town::ORE {
                    army::ORE_EACH
                } else {
                    0.0
                };
                s.push(Value::float(men * each));
            }
            "CREATE_PLATOON" => {
                // L'ultimo valore è quasi sempre zero e non si sa che cosa sia.
                s.pop();
                let (size, at) = (number(s), s.pop_vector());
                let kind = s.pop().bits as usize;
                let platoon = self.create_platoon(kind, at, size.max(0.0) as usize);
                s.push(platoon);
            }
            "TOWN_RECRUIT_PLATOON_OF_SIZE" => {
                let (size, town, rank) = (number(s), self.number(s.pop().bits), s.pop().bits);
                let platoon = town.and_then(|n| self.draft(n, rank, size.max(0.0) as usize));
                s.push(platoon.unwrap_or(Value {
                    bits: 0,
                    kind: OBJECT,
                }));
            }
            "CAN_TOWN_RECRUIT_PLATOON_OF_SIZE" => {
                let (size, _rank) = (number(s), s.pop());
                let town = self.number(s.pop().bits);
                let free = town.map_or(0, |n| self.recruits(n).len());
                s.push(Value::bool(free as f32 >= size));
            }
            "ID_ADULT_SIZE" => {
                let town = self.number(s.pop().bits);
                s.push(Value::float(town.map_or(0, |n| self.adults(n)) as f32));
            }
            "GET_NUM_OF_PLATOON_WARRIROS_OF_PLAYER" => {
                let side = number(s) as u32;
                s.push(Value::float(self.warriors(side) as f32));
            }
            "GET_ARMY_SIZE_IN_TOWN" => {
                let town = self.number(s.pop().bits);
                let all = self.army.platoons.iter();
                let mine = all.filter(|p| town.is_some() && p.town == town);
                let men: usize = mine.map(|p| p.men.len()).sum();
                s.push(Value::float(men as f32));
            }
            "PLATOON_MELEE_FIGHTING" | "GAME_PLATOON_FIGHTING" => {
                let id = s.pop().bits;
                s.push(Value::bool(self.fighting(id)));
            }
            "IS_PLATOON_IDLE" => {
                let id = s.pop().bits;
                let idle = self.orders_of(id) == 0 && !self.fighting(id);
                s.push(Value::bool(idle));
            }
            "GET_PLATOON_EXPERIENCE" => {
                // Si conta il livello, da 0 a 9.
                *self.missing.entry(id).or_default() += 1;
                let level = self.level(s.pop().bits);
                s.push(Value::float(level as f32));
            }
            "DISBAND_PLATOON" => {
                let id = s.pop().bits;
                self.disband(id);
            }
            "SET_MELEE_PLATOON_START_LEVEL" => self.army.start = s.pop().bits,
            // Qui il livello è già contato dopo i dieci da mischia.
            "SET_RANGED_PLATOON_START_LEVEL" => self.army.archers = s.pop().bits.max(10),
            "IS_GATE_OPEN" => {
                let id = s.pop().bits;
                s.push(Value::bool(self.gate_open(id)));
            }
            "SET_GATE_OPEN" | "SET_GATE_CLOSE" => {
                let id = s.pop().bits;
                self.set_gate(id, n.name == "SET_GATE_OPEN");
            }
            "SET_PLATOON_RESPONSE_TO_LOCAL_PLATOON_ATTACK" => {
                let (id, on) = (s.pop().bits, s.pop().bits != 0);
                let mut all = self.army.platoons.iter_mut();
                if let Some(p) = all.find(|p| p.id == id) {
                    p.wary = on;
                }
            }
            "ENABLE_DISABLE_PLATOON_RESPOND_TO_PLAYER_ARMIES" => {
                let (id, on) = (s.pop().bits, s.pop().bits != 0);
                let mut all = self.army.platoons.iter_mut();
                if let Some(p) = all.find(|p| p.id == id) {
                    p.spares = !on;
                }
            }
            "SPLIT_PLATOON_FROM_PLATOON" => {
                let (id, count) = (s.pop().bits, number(s));
                let platoon = self.split(id, count.max(0.0) as usize);
                s.push(platoon.unwrap_or(Value {
                    bits: 0,
                    kind: OBJECT,
                }));
            }
            "SET_PLATOONS_OF_TOWN_TO_TOWN" => {
                let (to, from) = (self.number(s.pop().bits), self.number(s.pop().bits));
                if let (Some(from), Some(to)) = (from, to) {
                    self.transfer(from, to);
                }
            }
            "PLATOON_CURRENT_ACTION_IS_POS" => {
                // L'azione non conta: con una posizione è sempre andarci.
                let (at, _action) = (s.pop_vector(), s.pop());
                let id = s.pop().bits;
                s.push(Value::bool(self.goes_to(id, at)));
            }
            "SET_PLATOON_RESPONSE_TO_TOWN_ATTACK" => {
                let town = self.number(s.pop().bits);
                let (id, on) = (s.pop().bits, s.pop().bits != 0);
                let mut all = self.army.platoons.iter_mut();
                if let Some(p) = all.find(|p| p.id == id) {
                    p.guards = town.filter(|_| on);
                }
            }
            "ADD_POSITION_TO_FRONT_OF_PLATOON_QUEUE" => {
                let (id, at) = (s.pop().bits, s.pop_vector());
                s.pop();
                let mut all = self.army.platoons.iter_mut();
                if let Some(p) = all.find(|p| p.id == id) {
                    p.orders.push_front(army::Order::Go(at));
                    p.marching = None;
                }
            }
            "ADD_WAYPOINT" => {
                let (route, at) = (s.pop().bits, s.pop_vector());
                self.army.routes.entry(route).or_default().push(at);
            }
            "MOVE_ALONG_WAYPOINTS" => {
                let (way, route, who) = (s.pop().bits, s.pop().bits, s.pop().bits);
                // Solo i plotoni sanno seguire un percorso.
                if !self.patrol(who, route, way) {
                    *self.missing.entry(id).or_default() += 1;
                }
            }
            "ARMY_FLAG_HELD" => {
                s.pop();
                s.push(Value::bool(self.army.banner.is_some()));
            }
            "IS_OBJECT_RECRUITING" => {
                let id = s.pop().bits;
                s.push(Value::bool(self.recruiting(id)));
            }
            "SET_TOWN_CAN_BE_TAKEN_FORCE" => {
                let (town, can) = (self.number(s.pop().bits), s.pop().bits != 0);
                if let Some(town) = town {
                    if can {
                        self.army.shielded.remove(&town);
                    } else {
                        self.army.shielded.insert(town);
                    }
                }
            }
            "TOWN_IS_UNDER_TAKEOVER" => {
                // L'ultimo valore è il giocatore che la conquista.
                let side = number(s) as u32;
                let town = self.number(s.pop().bits);
                s.push(Value::bool(
                    town.is_some_and(|n| self.under_takeover(n, side)),
                ));
            }
            "GET_PLATOON_OF_TYPE_IN_TOWN" => {
                // Il tipo, prima della città, è sempre la fanteria.
                *self.missing.entry(id).or_default() += 1;
                s.pop();
                let town = self.number(s.pop().bits);
                s.pop();
                s.push(Value {
                    bits: town.and_then(|n| self.platoon_in(n)).unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "GET_PLATOON_OF_PLAYER_NEAR_POSITION_IN_RADIUS" => {
                s.pop();
                let (reach, at) = (number(s), s.pop_vector());
                let near = self.platoon_near(number(s) as u32, at, reach);
                s.push(Value {
                    bits: near.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "GET_PLATOON_MEMBER_WITH_OFFSET" => {
                let (i, platoon) = (number(s) as usize, s.pop().bits);
                s.push(Value {
                    bits: self.men_of(platoon).get(i).copied().unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "GET_NUMBER_OF_VILLAGERS_IN_PLATOON" => {
                let men = self.men_of(s.pop().bits).len();
                s.push(Value::float(men as f32));
            }
            "GET_SIZE_OF_PLATOON_ACTION_QUEUE" => {
                let who = s.pop().bits;
                // Gli script tengono plotoni e catapulte nelle stesse liste.
                let orders = self.tasks_of(who).unwrap_or(self.orders_of(who));
                s.push(Value::float(orders as f32));
            }
            "CLEAR_PLATOON_ACTIONS" => {
                let id = s.pop().bits;
                self.enqueue(id, None);
                self.aim(id, 0, None);
            }
            "ADD_POSITION_TO_PLATOON_QUEUE" => {
                // Il primo valore è l'azione: con una posizione è andarci, o voltarsi da quella parte.
                let (id, at) = (s.pop().bits, s.pop_vector());
                let order = match s.pop().bits {
                    army::FACE => army::Order::Face(at),
                    _ => army::Order::Go(at),
                };
                self.enqueue(id, Some(order));
            }
            "OBJECT_ATTACK_OBJECT" => {
                // Gli ultimi due valori sono la forza, da 0 a 1, e un sì o no: non si sa che
                // cosa cambino.
                let (_, _) = (s.pop(), s.pop());
                let (target, id) = (s.pop().bits, s.pop().bits);
                self.assault(id, target);
            }
            "CAPTURE_ALL_ENEMY_TOWNS" => {
                let town = self.number(s.pop().bits);
                let side = self.side(town);
                self.surrender(side);
            }
            "ADD_OBJECT_TO_PLATOON_QUEUE" => {
                let (id, target, action) = (s.pop().bits, s.pop().bits, s.pop().bits);
                let order = self.order_for(action, target);
                if order.is_some() {
                    self.enqueue(id, order);
                }
            }
            "ADD_OBJECT_TO_FRONT_OF_PLATOON_QUEUE" => {
                let (id, target, action) = (s.pop().bits, s.pop().bits, s.pop().bits);
                let order = self.order_for(action, target);
                let mut all = self.army.platoons.iter_mut();
                if let Some((p, order)) = all.find(|p| p.id == id).zip(order) {
                    p.orders.push_front(order);
                    p.marching = None;
                }
            }
            "PLATOON_CURRENT_ACTION_IS_OBJECT" => {
                let (target, action, id) = (s.pop().bits, s.pop().bits, s.pop().bits);
                s.push(Value::bool(self.acts_on(id, action, target)));
            }
            "OBJECT_IS_MOVING" => {
                let id = s.pop().bits;
                s.push(Value::bool(self.moving(id)));
            }
            "GET_TOWN_STATUS" => {
                let town = self.number(s.pop().bits);
                let status = town.map_or(0, |n| self.town_status(n));
                s.push(Value::int(status as i32));
            }
            "ENABLE_DISABLE_TOOLBAR" => self.toolbar.present = s.pop().bits != 0,
            "SET_CAN_USE_BUILDING_TOOL" => self.toolbar.builds = s.pop().bits != 0,
            // Con 0 la barra resta com'è finché lo script parla.
            "SET_TOOLBAR_LOCKED" => self.toolbar.free = s.pop().bits != 0,
            "SET_TOOLBAR_MENU" => self.toolbar.show_menu(s.pop().bits),
            "GET_CURRENT_TOOLBAR_MENU" => s.push(Value::float(self.toolbar.menu() as f32)),
            // 0 chiusa, 2 aperta; 1 è probabilmente il passaggio fra le due, qui immediato.
            "SET_TOOLBAR_STATE" => self.toolbar.open = s.pop().bits != 0,
            "GET_TOOLBAR_STATE" => s.push(Value::float(if self.toolbar.open { 2.0 } else { 0.0 })),
            "SET_DRAW_TOOLBAR_IN_CUTSCENES" => self.toolbar.in_scenes = s.pop().bits != 0,
            "HIGHLIGHT_MENU_ITEM" => {
                let item = s.pop().bits;
                // Le prime 14 voci stanno in sottomenu che qui non ci sono.
                if item < 14 {
                    *self.missing.entry(id).or_default() += 1;
                }
                self.toolbar.point_at(Some(item));
            }
            "CLEAR_HIGHLIGHTED_MENU_ITEM" => self.toolbar.point_at(None),
            "CENTER_TRIBUTE_MENU_ON" => self.toolbar.centre = s.pop().bits,
            "ENABLE_DISABLE_TRIBUTE_MENU_SCROLL" => self.toolbar.scrolls = s.pop().bits != 0,
            "GET_LAST_TOOLBAR_BUTTON" => {
                let last = self.toolbar.last.map_or(-1.0, |(b, _)| b as f32);
                s.push(Value::float(last));
            }
            "GET_TIME_SINCE_LAST_TOOLBAR_BUTTON" => {
                let since = self.toolbar.last.map_or(f32::MAX, |(_, t)| self.clock - t);
                s.push(Value::float(since));
            }
            "SET_RESEARCH_AVAILABILITY" => {
                // L'ultimo valore è il giocatore: qui ne conta uno solo.
                let (player, state, artefact) = (number(s), s.pop().bits, s.pop().bits);
                if player == 0.0 {
                    self.toolbar.set_state(artefact, state);
                }
            }
            "GET_RESEARCH_AVAILABILITY" => {
                let state = self.toolbar.state(s.pop().bits);
                s.push(Value::float(state as f32));
            }
            "HAS_OBJECTIVE_BEEN_MET" => {
                let met = self.objectives.met(s.pop().bits);
                s.pop();
                s.push(Value::bool(met));
            }
            "SET_OBJECTIVE_PARENT" => {
                let (parent, id) = (s.pop().bits, s.pop().bits);
                self.objectives.nest(id, parent);
                s.pop();
            }
            "ENABLE_DISABLE_OBJECTIVE_MENU" => self.objectives_shown = s.pop().bits != 0,
            "SET_DRAW_OBJECTIVES_IN_WIDESCREEN" => {
                self.objectives_in_scenes = s.pop().bits != 0;
            }
            "INCREMENT_REWARD" => self.tribute += number(s),
            "SET_TRIBUTE_VISUAL" => self.tribute_shown = s.pop().bits != 0,
            "ENABLE_DISABLE_HAND_ICON_DRAW" => self.hand.icon_shown = s.pop().bits != 0,
            "SET_BINDABLE_HAND_ICON_TYPE" => {
                let (style, action) = (s.pop().bits, s.pop().bits);
                self.hand.icon = (action, style);
            }
            "GET_BINDABLE_ACTION_BEING_PERFORMED" => {
                let action = s.pop().bits;
                s.push(Value::bool(self.hand.action == Some(action)));
            }
            "SET_INTERFACE_INTERACTION" => self.steering.mode = s.pop().bits,
            "PLAY HAND DEMO" => {
                // Gli ultimi due valori sono sempre zero.
                s.pop();
                s.pop();
                let name = self.text(s.pop().bits);
                self.steering.demo = Some((name, 0.0));
            }
            // Gli script aspettano che diventi vero dopo averla avviata: vuol dire "finita".
            "IS_PLAYING_HAND_DEMO" => s.push(Value::bool(self.steering.demo.is_none())),
            "GET_CAMERA_ALTITUDE" => {
                let [x, y, z] = self.eye.value();
                let ground = self.ground.as_ref().map_or(0.0, |g| g(x, z));
                s.push(Value::float(y - ground.max(self.water)));
            }
            // Solo il bastone in fiamme dell'isola 2: qui basta che la fisica lo posi a terra.
            "SET_OBJECT_CYLINDAR_OVERRIDE" => {
                let (thing, _) = (s.pop().bits, s.pop());
                self.launch(thing, [0.0; 3]);
                *self.missing.entry(id).or_default() += 1;
            }
            "SET_ID_MOVEABLE" => {
                let (id, allowed) = (s.pop().bits, s.pop().bits != 0);
                if let Some(t) = self.things.get_mut(&id) {
                    t.rooted = !allowed;
                }
            }
            "MOVE_VILLAGER_FOCUS" => {
                let to = s.pop_vector();
                if let Some(t) = self.things.get_mut(&s.pop().bits) {
                    t.face(to);
                }
            }
            "LOAD_MAP" => self.next_map = Some(self.text(s.pop().bits)),
            "SAVE_MY_CREATURE" => self.save_pet(),
            "LOAD_MY_CREATURE" => {
                let at = s.pop_vector();
                self.load_pet(at);
            }
            "SET_LEASH_WORKS" => {
                let id = s.pop().bits;
                let works = s.pop().bits != 0;
                if let Some(c) = self.creature_mut(id) {
                    c.leashable = works;
                }
            }
            "IS_LEASHED" => {
                let id = s.pop().bits;
                s.push(Value::bool(self.tether(id).is_some()));
            }
            "IS_LEASHED_TO_OBJECT" => {
                let to = Tether::Thing(s.pop().bits);
                let id = s.pop().bits;
                s.push(Value::bool(self.tether(id) == Some(to)));
            }
            "GET_OBJECT_OBJECT_LEASHED_TO" => {
                let bits = match self.tether(s.pop().bits) {
                    Some(Tether::Thing(id)) => id,
                    _ => 0,
                };
                s.push(Value { bits, kind: OBJECT });
            }
            "ATTACH_OBJECT_LEASH_TO_OBJECT" | "ATTACH_OBJECT_LEASH_TO_HAND" => {
                let to = if n.pops == 2 {
                    Tether::Thing(s.pop().bits)
                } else {
                    Tether::Hand
                };
                let id = s.pop().bits;
                if let Some(c) = self.creature_mut(id) {
                    c.tether = Some(to);
                }
            }
            "CREATURE_DO_ACTION" => {
                // L'ultimo valore è sempre zero.
                s.pop();
                let (target, action) = (s.pop().bits, s.pop().bits);
                if !self.assign(s.pop().bits, action, target) {
                    *self.missing.entry(id).or_default() += 1;
                }
            }
            "GET_CREATURE_CURRENT_ACTION" => {
                let action = self.action(s.pop().bits);
                s.push(action);
            }
            "SET_SCRIPT_CREATURE_INTERACT" => {
                // Da qui lo script aspetta un premio o una punizione: quelli di prima non contano.
                let id = s.pop().bits;
                if s.pop().bits != 0 {
                    if let Some(c) = self.creature_mut(id) {
                        c.feedback = 0.0;
                    }
                }
            }
            "GET_CREATURE_FEEDBACK" => {
                let c = self.creature_mut(s.pop().bits);
                s.push(Value::float(c.map_or(0.0, |c| c.feedback)));
            }
            "SET_CREATURE_TOOLTIP" => {
                let line = s.pop().bits as usize;
                if let Some(t) = self.things.get_mut(&s.pop().bits) {
                    t.title = Some(line);
                }
            }
            "CLEAR_CREATURE_TOOLTIP" => {
                if let Some(t) = self.things.get_mut(&s.pop().bits) {
                    t.title = None;
                }
            }
            "MOUSE_BUTTON_DOUBLE_CLICKED_OR_CLICKED" => {
                // Prima il tasto: 0 è quello delle azioni, 1 quello che sposta la telecamera.
                // Qui è lo stesso, ma `Land1WatchClicks` usa 1 per correggere chi sbaglia.
                let twice = s.pop().bits != 0;
                let acting = s.pop().bits == 0;
                let tapped = self.hand.tapped.is_some_and(|t| t || !twice);
                s.push(Value::bool(acting && tapped));
            }
            "CLEAR_CLICKED_BUTTON" => {
                s.pop();
                s.pop();
                self.hand.tapped = None;
            }
            "GET_TOWN_WITH_ID" => {
                let town = self.town(number(s) as u32);
                s.push(Value {
                    bits: town.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "CREATE_SIEGE_WEAPON" => {
                let (at, town, level) = (s.pop_vector(), s.pop().bits, s.pop().bits);
                let town = self.number(town);
                let engine = self.create_engine(level, town, at);
                s.push(engine);
            }
            "TOWN_RECRUIT_SIEGEWEAPON" => {
                let (town, level) = (self.number(s.pop().bits), s.pop().bits);
                let engine = town.and_then(|n| self.draft_engine(level, n));
                s.push(engine.unwrap_or(Value {
                    bits: 0,
                    kind: OBJECT,
                }));
            }
            "SET_SIEGE_WEAPON_START_LEVEL" => self.siege.start = s.pop().bits,
            "ADD_POSITION_TO_SIEGE_WEAPON_QUEUE" => {
                let (engine, at, action) = (s.pop().bits, s.pop_vector(), s.pop().bits);
                self.aim(engine, action, Some(Self::task_at(action, at)));
            }
            "ADD_OBJECT_TO_SIEGE_WEAPON_QUEUE" => {
                let (engine, target, action) = (s.pop().bits, s.pop().bits, s.pop().bits);
                self.aim(engine, action, Some(siege::Task::Raze(target)));
            }
            "CLEAR_SIEGE_WEAPON_ACTIONS" => {
                let engine = s.pop().bits;
                self.aim(engine, 0, None);
            }
            "ENABLE_DISABLE_SIEGE_WEAPON_AUTO_ATTACK" => {
                let (engine, on) = (s.pop().bits, s.pop().bits != 0);
                self.engine_auto(engine, on);
            }
            "GET_SIEGE_WEAPON_OF_PLAYER_NEAR_POSITION_IN_RADIUS" => {
                let (reach, at) = (number(s), s.pop_vector());
                let near = self.engine_near(number(s) as u32, at, reach);
                s.push(Value {
                    bits: near.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "MOST_EXPERIENCED_SIEGE_WEAPON_PLAYER" => {
                let best = self.best_engine(number(s) as u32);
                s.push(Value {
                    bits: best.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "SIEGE_WEAPON_CURRENT_ACTION_IS_OBJECT" => {
                let (target, action, engine) = (s.pop().bits, s.pop().bits, s.pop().bits);
                s.push(Value::bool(self.engine_acts(engine, action, Ok(target))));
            }
            "SIEGE_WEAPON_CURRENT_ACTION_IS_POS" => {
                let (at, action, engine) = (s.pop_vector(), s.pop().bits, s.pop().bits);
                s.push(Value::bool(self.engine_acts(engine, action, Err(at))));
            }
            "GET_NEARBY_WALL_SEGMENT" => {
                let (reach, at) = (number(s), s.pop_vector());
                s.push(Value {
                    bits: self.wall_at(at, reach).unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "OBJECT_CAN_NAV_TO_POS" | "OBJECT_CAN_NAV_TO_OBJECT" => {
                let to = match n.name {
                    "OBJECT_CAN_NAV_TO_POS" => s.pop_vector(),
                    _ => self.position(s.pop().bits),
                };
                let who = s.pop().bits;
                let side = self.owner(who).unwrap_or(0.0) as u32;
                let can =
                    self.things.contains_key(&who) && self.reachable(self.position(who), to, side);
                s.push(Value::bool(can));
            }
            "MERGE_PLATOON_INTO_PLATOON" => {
                let (into, from) = (s.pop().bits, s.pop().bits);
                self.merge(from, into);
            }
            "GET_SOLDIERS_IN_TOWN" => {
                let town = self.number(s.pop().bits);
                let all = self.army.platoons.iter();
                let ours = all.filter(|p| town.is_some() && p.town == town);
                let men: usize = ours.map(|p| p.men.len()).sum();
                s.push(Value::float(men as f32));
            }
            "IS_FIGHTING" => {
                // Una creatura per ora non combatte mai.
                let who = s.pop().bits;
                if self.things.get(&who).is_some_and(|t| t.creature.is_some()) {
                    *self.missing.entry(id).or_default() += 1;
                }
                let platoon = self.things.get(&who).and_then(|t| t.platoon);
                s.push(Value::bool(self.fighting(platoon.unwrap_or(who))));
            }
            "GET_NUMBER_BUILT_IN_TOWN" | "GET_NUMBER_UNBUILT_IN_TOWN" => {
                let (town, kind) = (s.pop().bits, s.pop().bits);
                let count = |built| self.number_in(thing::ABODE, kind, town, built);
                let built = count(1.0);
                let count = match n.name {
                    "GET_NUMBER_BUILT_IN_TOWN" => built,
                    _ => count(0.0) - built,
                };
                s.push(Value::float(count as f32));
            }
            "BUILD_BUILDING_OF_TYPE_IN_GROUP" => {
                let (group, kind, town) = (number(s) as u32, s.pop().bits, s.pop().bits);
                s.push(Value {
                    bits: self.begin(town, kind, group).unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "IS_TOWN_SETTLEMENT" => {
                let town = self.number(s.pop().bits);
                s.push(Value::bool(
                    town.is_some_and(|n| self.settlements.contains(&n)),
                ));
            }
            "GET_TOWN_PREVIOUS_OWNER" => {
                let town = self.number(s.pop().bits);
                let taken = town.and_then(|n| self.capture(n));
                let owner = taken.map_or_else(|| self.side(town), |t| t.1);
                s.push(Value::float(owner as f32));
            }
            "GET_PLAYER_CAPTURING" => {
                let town = self.number(s.pop().bits);
                let captor = town.and_then(|n| self.captor(n));
                s.push(Value::float(captor.unwrap_or(army::NEUTRAL) as f32));
            }
            // Gli script leggono questi tempi ma non li usano: per ciò che non è mai successo
            // lo zero è una scelta nostra.
            "GET_TIME_SINCE_CAPTURE"
            | "GET_TIME_SINCE_MIGRATION_STARTED"
            | "GET_TIME_SINCE_MIGRATION_ARRIVED"
            | "GET_TIME_SINCE_MIGRATION_ACCEPTED" => {
                let town = self.number(s.pop().bits);
                let since = town.and_then(|town| match n.name {
                    "GET_TIME_SINCE_CAPTURE" => self.capture(town).map(|t| t.0),
                    "GET_TIME_SINCE_MIGRATION_STARTED" => {
                        self.migrations.started.get(&town).copied()
                    }
                    "GET_TIME_SINCE_MIGRATION_ARRIVED" => {
                        self.migrations.arrived.get(&town).copied()
                    }
                    _ => self.migrations.moved.get(&town).copied(),
                });
                s.push(Value::float(since.map_or(0.0, |t| self.clock - t)));
            }
            "GET_TOTAL_MIGRATIONS_ACCPETED" => {
                let town = self.number(s.pop().bits);
                let count = town.and_then(|n| self.migrations.welcomed.get(&n));
                s.push(Value::float(count.map_or(0.0, |&c| c as f32)));
            }
            "GET_NUM_OF_PLATOONS_OF_PLAYER" => {
                let side = number(s) as u32;
                s.push(Value::float(self.platoons_of(side) as f32));
            }
            "OBJECT_CAPACITY" => {
                // Per ora si sa quanta gente sta in una città, non in un singolo edificio.
                let town = self.number(s.pop().bits);
                if town.is_none() {
                    *self.missing.entry(id).or_default() += 1;
                }
                s.push(Value::float(town.map_or(0.0, |_| self.beds(town) as f32)));
            }
            "SET_TOWN_MAX_POPULATION" => {
                let most = number(s).max(0.0) as usize;
                if let Some(town) = self.number(s.pop().bits) {
                    self.crowds.insert(town, most);
                }
            }
            "TOWN_CAN_MIGRATE" => {
                let (to, from) = (self.number(s.pop().bits), self.number(s.pop().bits));
                let can = s.pop().bits != 0;
                if let Some(towns) = from.zip(to) {
                    self.migrations.allowed.insert(towns, can);
                }
            }
            "CREATE_RANDOM_VILLAGER_OF_TRIBE" => {
                let at = s.pop_vector();
                let tribe = s.pop().bits.min(4);
                // Sette mestieri per popolo: il primo è femminile.
                let job = if self.random(0.0, 1.0) < 0.5 {
                    0.0
                } else {
                    self.random(1.0, 6.0)
                };
                let id = self.new_id();
                let sub_kind = tribe * 7 + job.clamp(0.0, 6.0) as u32;
                let mut person = Thing::new(thing::VILLAGER, sub_kind, self.on_ground(at));
                person.scripted = true;
                self.things.insert(id.bits, person);
                s.push(id);
            }
            "CALL_BUILDING_IN_TOWN" => {
                s.pop();
                let (built, town, kind) = (number(s), s.pop().bits, s.pop().bits);
                // La prima delle due funzioni con questo nome cerca un cantiere.
                let found = match id {
                    71 => self.unfinished(kind, town, built),
                    _ => self.building(kind, town, built),
                };
                if found.is_none() {
                    *self.missing.entry(id).or_default() += 1;
                }
                s.push(Value {
                    bits: found.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "CALL_IN" => {
                // Come CALL_NEAR, 1 alla fine non ridà ciò che è già stato trovato.
                let fresh = s.pop().bits != 0;
                let (town, sub, kind) = (s.pop().bits, s.pop().bits, s.pop().bits);
                let any = sub == fixture::ANY && matches!(kind, thing::FIELD | thing::VILLAGER);
                let found = if any {
                    self.call_in(kind, town, fresh)
                } else if kind == thing::ABODE && sub != fixture::ANY {
                    self.building(sub, town, 0.0)
                } else {
                    *self.missing.entry(id).or_default() += 1;
                    None
                };
                s.push(Value {
                    bits: found.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "GET_HAND_POSITION" => s.push_vector(self.hand.position),
            "GET_OBJECT_HAND_IS_OVER" | "GET_OBJECT_HELD" => {
                let held = n.name == "GET_OBJECT_HELD";
                // Con un valore chiede che cosa tiene quella creatura.
                let id = match (held, n.pops) {
                    (true, 1) => self.held_by(s.pop().bits),
                    (true, _) => self.hand.held,
                    _ => self.hand.over,
                };
                s.push(Value {
                    bits: id.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "GAME_THING_CLICKED" => {
                // Il valore dopo l'oggetto chiede un doppio clic: vale 1 solo dove i consiglieri
                // dicono "clicca due volte". L'ultimo è sempre zero.
                s.pop();
                let twice = s.pop().bits != 0;
                let id = s.pop().bits;
                let clicked = self.hand.clicked == Some(id) && (self.hand.twice || !twice);
                s.push(Value::bool(clicked));
            }
            "GET_OBJECT_CLICKED" => {
                s.pop();
                s.push(Value {
                    bits: self.hand.clicked.unwrap_or(0),
                    kind: OBJECT,
                });
            }
            "CLEAR_CLICKED_POSITION" => {
                s.pop();
                self.hand.tapped = None;
            }
            "CLEAR_CLICKED_OBJECT" => {
                s.pop();
                self.hand.clicked = None;
            }
            "EMPTY_PLAYER_HAND" => {
                self.hand.emptied = true;
                self.army.banner = None;
                self.drop_plan();
            }
            "SET_ID_PICKUPABLE" => {
                let (id, allowed) = (s.pop().bits, s.pop().bits != 0);
                if let Some(t) = self.things.get_mut(&id) {
                    t.fixed = !allowed;
                }
            }
            "SET_OBJECT_COLOUR" => {
                let (b, g, r) = (number(s), number(s), number(s));
                let thing = self.things.get_mut(&s.pop().bits);
                if let Some(e) = thing.and_then(|t| t.effect.as_mut()) {
                    let colour = [r, g, b].map(|v| (v / 255.0).clamp(0.0, 1.0));
                    e.tint[..3].copy_from_slice(&colour);
                }
            }
            // Una scena parte e finisce a velocità normale.
            "START_GAME_SPEED" | "END_GAME_SPEED" => self.speed = 1.0,
            "SET_GAMESPEED" => self.speed = number(s).max(0.0),
            "SET_GAME_TIME" => self.sky.set(number(s)),
            "MOVE_GAME_TIME" => {
                let (seconds, to) = (number(s), number(s));
                self.sky.go(to, seconds);
            }
            "GAME_TIME_ON_OFF" => self.sky.run(s.pop().bits != 0),
            "SKY_IS_IN_TRANSITION" => s.push(Value::bool(self.sky.moving())),
            "HAND_OVER_SKY" => s.push(Value::bool(self.sky.pointed())),
            "SET_DEFINED_SKY" => {
                let (seconds, name) = (number(s), s.pop().bits);
                let on = s.pop().bits != 0;
                let name = if on {
                    self.text(name)
                } else {
                    "default".into()
                };
                self.sky.define(&name, seconds);
            }
            "GET_GAME_TIME" => s.push(Value::float(self.sky.hour())),
            "SET_PERSISTENT_DATA" => {
                let value = s.pop();
                let name = self.text(s.pop().bits);
                self.persistent.insert(name, value);
            }
            "GET_PERSISTENT_DATA" => {
                let value = self.persistent.get(&self.text(s.pop().bits));
                s.push(value.copied().unwrap_or(Value::ZERO));
            }
            "GET_MUSIC_EVENT_TIME" => {
                let (event, music) = (self.text(s.pop().bits), self.text(s.pop().bits));
                s.push(Value::float(self.sounds.cue(&music, &event)));
            }
            "SHAKE_CAMERA" => self.shake = number(s).max(0.0),
            "STOP_SHAKE_CAMERA" => self.shake = 0.0,
            "STORE_CAMERA_DETAILS" => {
                self.stored = Some((self.eye.value(), self.focus.value()));
            }
            "RESTORE_CAMERA_DETAILS" => {
                if let Some((eye, focus)) = self.stored {
                    (self.eye_follow, self.focus_follow) = (None, None);
                    self.look(eye, focus);
                }
            }
            // Le bande compaiono di colpo: il passaggio è sempre concluso.
            "WIDESCREEN_TRANSISTION_FINISHED" => s.push(Value::bool(true)),
            _ => self.skip(id, s),
        }
    }
}

/// Script e mondo che avanzano insieme.
pub struct Game<'p> {
    pub vm: Vm<'p>,
    pub world: World,
    /// Tempo non ancora trasformato in turni.
    pending: f32,
}

impl<'p> Game<'p> {
    pub fn new(program: &'p Program, mut world: World) -> Self {
        world.strings.clone_from(&program.data);
        Self {
            vm: Vm::new(program),
            world,
            pending: 0.0,
        }
    }

    /// Gli script vanno a 10 turni al secondo, la telecamera segue ogni fotogramma.
    pub fn advance(&mut self, mut dt: f32) -> Result<(), Fault> {
        const TURN: f32 = 1.0 / TURNS_PER_SECOND;
        while self.pending + dt >= TURN {
            let step = TURN - self.pending;
            self.world.advance(step);
            self.vm.turn(&mut self.world)?;
            dt -= step;
            self.pending = 0.0;
        }
        self.pending += dt;
        self.world.advance(dt);
        Ok(())
    }

    /// Nessuno script ancora in corso.
    pub fn finished(&self) -> bool {
        self.vm.tasks().is_empty()
    }
}
