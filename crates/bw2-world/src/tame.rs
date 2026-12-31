//! La creatura di chi gioca: il guinzaglio, gli ordini, le carezze e gli schiaffi.
//!
//! Che cosa succede lo dicono gli script di `Land3CreatureTutorial`; soglie e istanti in cui un
//! oggetto passa di mano sono scelti guardando le animazioni.

use crate::{
    creature::Creature,
    thing::{self, Act, Walk},
    Thing, Vec3, World,
};
use bw2_script::vm::Value;
use std::collections::{HashMap, VecDeque};

/// A che cosa è legata una creatura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tether {
    Hand,
    Thing(u32),
}

/// Azioni con il numero degli script. 9 serve per mangiare chi si ha in mano, 48 per il campo,
/// 264 finisce con un cittadino in mano, che 49 rimette a terra. 15 e 159 addormentano, la
/// prima nel recinto e la seconda all'aperto.
const EAT: u32 = 9;
const SLEEP: [u32; 2] = [15, 159];
const GRAZE: u32 = 48;
const PUT_DOWN: u32 = 49;
const TAKE: u32 = 264;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Deed {
    Take,
    Graze,
    Eat,
    PutDown,
    Doze,
    Sleep,
}

impl Deed {
    /// Animazione, e a che punto fa effetto: è quando la mano tocca terra, o la bocca.
    fn clip(self) -> (&'static str, f32) {
        match self {
            Self::Take | Self::Graze => ("n_pickup_front_right", 0.5),
            Self::Eat => ("n_object_remove_eat", 0.4),
            Self::PutDown => ("n_object_remove_put_down", 0.5),
            Self::Doze => ("n_static_start_sleep", 1.0),
            Self::Sleep => ("n_static_sleep", 1.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Fino a dove la mano arriva al bersaglio.
    Approach,
    /// Con la mano verso il bersaglio.
    Turn,
    Do(Deed),
}

#[derive(Debug, Clone)]
pub(crate) struct Task {
    pub action: u32,
    target: u32,
    steps: VecDeque<Step>,
    /// Il primo passo è cominciato, e ha già avuto effetto.
    begun: bool,
    done: bool,
}

impl Task {
    fn next(&mut self) {
        self.steps.pop_front();
        (self.begun, self.done) = (false, false);
    }
}

/// Che cosa c'era sotto la mano quando si è premuto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Press {
    Ground,
    Thing,
    /// La creatura: da qui in poi la si accarezza o la si schiaffeggia.
    Creature,
    /// Ha preso il guinzaglio o dato un ordine.
    Order,
}

/// Secondi entro cui due clic diventano uno doppio.
const TWICE: f32 = 0.45;
/// Velocità della mano, in radianti al secondo visti dalla telecamera: sopra la prima è uno
/// schiaffo, sotto la seconda è ferma.
const SLAP: f32 = 1.6;
const STILL: f32 = 0.05;
/// Secondi di carezze prima che contino.
const STROKE: f32 = 0.5;
/// Quanto raccolto mangia una creatura.
const MEAL: f32 = 0.25;
/// Di quanto può sbagliare la distanza dal bersaglio.
const SLACK: f32 = 0.15;

/// Ciò che chi gioca porta da un'isola all'altra.
#[derive(Debug, Default)]
pub struct Baggage {
    persistent: HashMap<String, Value>,
    species: u32,
    saved: Option<(u32, Creature)>,
}

impl World {
    /// Prepara la partenza da quest'isola.
    pub fn pack(&mut self) -> Baggage {
        Baggage {
            persistent: std::mem::take(&mut self.persistent),
            species: self.species,
            saved: self.saved.take(),
        }
    }

    /// Prima di avviare gli script della nuova isola.
    pub fn unpack(&mut self, baggage: Baggage) {
        self.persistent = baggage.persistent;
        self.species = baggage.species;
        self.saved = baggage.saved;
    }

    pub(crate) fn save_pet(&mut self) {
        let pet = self.pet().and_then(|id| self.things.get(&id));
        let pet = pet.and_then(|t| Some((t.sub_kind, t.creature.clone()?)));
        self.saved = pet.or(self.saved.take());
    }

    /// La creatura messa da parte torna nel mondo; senza, lo script ne crea una nuova.
    pub(crate) fn load_pet(&mut self, at: Vec3) {
        if let Some((species, creature)) = self.saved.clone() {
            self.bring(species, creature.rested(), at);
        }
    }

    /// La creatura di chi gioca, se è nel mondo.
    pub fn pet(&self) -> Option<u32> {
        self.pet.filter(|id| self.things.contains_key(id))
    }

    /// Mette nel mondo la creatura di chi gioca, come se l'avesse portata da un'altra isola.
    pub fn adopt_pet(&mut self, species: u32, at: Vec3, growth: f32) -> Value {
        let mut creature = Creature::new(species, &self.clips);
        creature.grow(growth);
        self.bring(species, creature, at)
    }

    fn bring(&mut self, species: u32, creature: Creature, mut at: Vec3) -> Value {
        if let Some(ground) = &self.ground {
            at[1] = ground(at[0], at[2]);
        }
        let mut thing = Thing::new(crate::creature::TRAINED, species, at);
        thing.creature = Some(creature);
        let id = self.new_id();
        self.things.insert(id.bits, thing);
        (self.pet, self.species) = (Some(id.bits), species);
        id
    }

    /// Un campo o un oggetto disegnato dall'isola sotto un punto del terreno: la mano non lo
    /// può sollevare, ma ci si può cliccare sopra.
    pub fn still_at(&self, point: Vec3) -> Option<u32> {
        const NEAR: f32 = 3.0;
        const FURROW: f32 = 2.5;
        let far = |t: &Thing| {
            let flat = |[x, _, z]: Vec3| {
                (t.position[0] + x - point[0]).hypot(t.position[2] + z - point[2])
            };
            let whole = flat([0.0; 3]);
            // Un campo è largo: conta la pianta più vicina.
            if t.is_site() {
                return whole - 3.5;
            }
            let plants = t.copies.iter().map(|&c| flat(c) + NEAR - FURROW);
            plants.fold(whole, f32::min)
        };
        let still = self
            .things
            .iter()
            .filter(|(_, t)| !t.limbo && (t.is_still() || t.is_site() || t.kind == thing::FIELD));
        let near = still.map(|(&id, t)| (far(t), id));
        let near = near.filter(|(d, _)| *d < NEAR);
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, id)| id)
    }

    /// Ciò che nessuno script ha ancora cercato: un campo, da cui cogliere il grano, e con il
    /// guinzaglio in mano anche gli alberi e le rocce da indicare alla creatura.
    pub fn point_out(&mut self, point: Vec3) -> Option<u32> {
        let leash = self.leash_in_hand().is_some();
        let far = |f: &crate::Fixture| {
            let reach = match f.kind {
                thing::FIELD => 8.0,
                thing::TREE | thing::ROCK | thing::ORE_ROCK if leash => 1.5,
                _ => return None,
            };
            let [x, _, z] = f.position;
            let far = (x - point[0]).hypot(z - point[2]);
            (far < reach).then_some(far)
        };
        let near = self.fixtures.iter().enumerate();
        let near = near.filter_map(|(i, f)| Some((far(f)?, i)));
        let (_, i) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some(self.adopt(i))
    }

    fn creature(&self, id: u32) -> Option<&Creature> {
        self.things.get(&id)?.creature.as_ref()
    }

    pub(crate) fn creature_mut(&mut self, id: u32) -> Option<&mut Creature> {
        self.things.get_mut(&id)?.creature.as_mut()
    }

    /// Estremi del guinzaglio, se c'è: il collo della creatura e chi la tiene.
    pub fn leash(&self) -> Option<[Vec3; 2]> {
        let t = self.things.get(&self.pet()?)?;
        let c = t.creature.as_ref()?;
        let [x, y, z] = t.position;
        let neck = [x, y + c.height() * 0.75, z];
        let other = match c.tether? {
            Tether::Hand => self.hand.position,
            Tether::Thing(id) => {
                let [x, y, z] = self.things.get(&id)?.position;
                [x, y + 2.0, z]
            }
        };
        Some([neck, other])
    }

    fn leash_in_hand(&self) -> Option<u32> {
        let id = self.pet()?;
        (self.creature(id)?.tether == Some(Tether::Hand)).then_some(id)
    }

    /// Prende o lascia il guinzaglio.
    pub fn toggle_leash(&mut self) {
        let Some(c) = self.pet().and_then(|id| self.creature_mut(id)) else {
            return;
        };
        if c.leashable {
            c.tether = match c.tether {
                Some(Tether::Hand) => None,
                _ => Some(Tether::Hand),
            };
        }
    }

    /// Chi gioca ha premuto su un oggetto o a vuoto. Vero se il gesto riguarda la creatura, e
    /// quindi la mano non deve prendere niente.
    pub fn press(&mut self, over: Option<u32>) -> bool {
        self.hand.taps += 1;
        let again = self.hand.last.replace((over, self.clock));
        self.hand.twice = again.is_some_and(|(o, t)| o == over && self.clock - t < TWICE);
        if let Some(id) = over {
            self.hand.click(id);
        }
        if self.press_banner(over) {
            self.hand.pressed = Some(Press::Order);
            return true;
        }
        if over.is_none() && self.leash_in_hand().is_none() && self.press_gate() {
            self.hand.pressed = Some(Press::Order);
            return true;
        }
        let press = match (over, self.pet(), self.leash_in_hand()) {
            (Some(id), Some(pet), held) if id == pet => {
                let take = held.is_none() && self.creature(pet).is_some_and(|c| c.leashable);
                if let Some(c) = self.creature_mut(pet) {
                    if take {
                        c.tether = Some(Tether::Hand);
                    } else {
                        c.feedback = 0.0;
                    }
                }
                self.hand.rubbed = 0.0;
                if take {
                    Press::Order
                } else {
                    Press::Creature
                }
            }
            (Some(id), _, Some(pet)) => {
                self.order(pet, id, self.hand.twice);
                Press::Order
            }
            (Some(_), ..) => Press::Thing,
            (None, ..) => Press::Ground,
        };
        self.hand.pressed = Some(press);
        matches!(press, Press::Creature | Press::Order)
    }

    /// Chi gioca ha lasciato il tasto; `still` se nel frattempo la mano non si è spostata.
    /// Un doppio clic a terra chiede di avvicinarsi a quel punto, che viene restituito.
    pub fn let_go(&mut self, still: bool) -> Option<Vec3> {
        self.stop_building();
        self.put_down();
        self.sky.let_go();
        self.pitch_tent();
        // Trascinata, la bandiera si posa lasciando il tasto; altrimenti serve un altro clic.
        if !still {
            self.command();
        }
        let press = self.hand.pressed.take();
        if press.is_none() || !still {
            return None;
        }
        self.hand.tapped = Some(self.hand.twice);
        if press != Some(Press::Ground) {
            return None;
        }
        let to = self.hand.position;
        match self.leash_in_hand() {
            Some(pet) => self.send(pet, to),
            None if self.hand.twice => return Some(to),
            None => {}
        }
        None
    }

    /// Fa camminare qualcuno fino a un punto, lasciando perdere il resto.
    pub(crate) fn send(&mut self, id: u32, to: Vec3) {
        if let Some(t) = self.things.get_mut(&id) {
            t.act = None;
            t.walk = Some(Walk { to, time: 0.0 });
            if let Some(c) = &mut t.creature {
                (c.toward, c.task) = (None, None);
            }
        }
    }

    /// Vero mentre la mano è premuta sulla creatura.
    pub fn petting(&self) -> bool {
        self.hand.pressed == Some(Press::Creature)
    }

    /// Con il guinzaglio in mano un clic è un ordine, un doppio clic lega la creatura.
    fn order(&mut self, pet: u32, id: u32, twice: bool) {
        let Some(kind) = self.things.get(&id).map(|t| t.kind) else {
            return;
        };
        match kind {
            thing::FIELD => {
                self.assign(pet, GRAZE, id);
            }
            thing::VILLAGER | thing::CHILD | thing::ANIMAL => {
                self.assign(pet, TAKE, id);
            }
            thing::ROCK | thing::ORE_ROCK | thing::TREE | thing::ABODE | thing::MOBILE if twice => {
                if let Some(c) = self.creature_mut(pet) {
                    c.tether = Some(Tether::Thing(id));
                }
            }
            _ => {}
        }
    }

    /// La mano si muove sulla creatura: piano la accarezza, in fretta la schiaffeggia.
    pub fn rub(&mut self, speed: f32, dt: f32) {
        let hand = self.hand.position[1];
        let Some(t) = self.pet().filter(|_| self.petting()) else {
            return;
        };
        let Some(t) = self.things.get_mut(&t) else {
            return;
        };
        let Some(c) = &mut t.creature else { return };
        let high = (hand - t.position[1]) / c.height();
        let slapped = self.hand.rubbed < 0.0;
        // Vicino al collo, alla vita o ai piedi. Non tutte le specie hanno ogni animazione.
        let part = usize::from(high < 0.66) + usize::from(high < 0.33);
        let clips = if speed > SLAP {
            if !slapped {
                c.feedback = c.feedback.min(0.0) - MEAL;
            }
            self.hand.rubbed = -0.3;
            [
                "punish_head_slap_r",
                "punish_waist_slap_r",
                "punish_feet_slap_r",
            ]
        } else if slapped {
            // Finché la mano non rallenta è ancora lo stesso schiaffo.
            self.hand.rubbed = (self.hand.rubbed + dt).min(0.0);
            return;
        } else if speed > STILL && c.feedback >= 0.0 {
            self.hand.rubbed += dt;
            if self.hand.rubbed < STROKE {
                return;
            }
            c.feedback = (c.feedback + dt * 0.5).min(1.0);
            ["reward_head", "reward_belly", "reward_foot_r"]
        } else {
            return;
        };
        if slapped || c.task.is_some() || (t.act.is_some() && c.feedback > 0.0) {
            return;
        }
        let name = |part: usize| format!("{}/n_{}", c.model, clips[part]);
        let clip = Some(name(part)).filter(|n| self.clips.contains_key(n));
        let clip = clip.unwrap_or_else(|| name(0));
        if self.clips.contains_key(&clip) {
            (t.act, t.walk) = (Some(once(clip)), None);
        }
    }

    /// Affida un compito a una creatura; falso se non si sa che cosa voglia dire il numero.
    pub(crate) fn assign(&mut self, id: u32, action: u32, target: u32) -> bool {
        let near = |deed| vec![Step::Approach, Step::Turn, Step::Do(deed)];
        let holding = self.creature(id).and_then(|c| c.holding);
        let steps = match action {
            EAT if holding == Some(target) => vec![Step::Do(Deed::Eat)],
            EAT => [near(Deed::Take), vec![Step::Do(Deed::Eat)]].concat(),
            GRAZE => [near(Deed::Graze), vec![Step::Do(Deed::Eat)]].concat(),
            PUT_DOWN => vec![Step::Do(Deed::PutDown)],
            TAKE => near(Deed::Take),
            _ if SLEEP.contains(&action) => {
                vec![Step::Do(Deed::Doze), Step::Do(Deed::Sleep)]
            }
            _ => return false,
        };
        let Some(t) = self.things.get_mut(&id) else {
            return true;
        };
        let Some(c) = &mut t.creature else {
            return true;
        };
        // Chi gioca e lo script possono chiedere la stessa cosa: non si ricomincia da capo.
        let same = |task: &Task| (task.action, task.target) == (action, target);
        if c.task.as_ref().is_some_and(same) {
            return true;
        }
        c.toward = None;
        c.task = Some(Task {
            action,
            target,
            steps: steps.into(),
            begun: false,
            done: false,
        });
        (t.act, t.walk) = (None, None);
        true
    }

    /// Porta avanti i compiti di tutte le creature.
    pub(crate) fn work(&mut self) {
        let busy = |(&id, t): (&u32, &Thing)| {
            let task = t.creature.as_ref()?.task.clone()?;
            Some((id, task))
        };
        let tasks: Vec<_> = self.things.iter().filter_map(busy).collect();
        for (id, mut task) in tasks {
            let goes_on = self.step(id, &mut task).is_some() && !task.steps.is_empty();
            if let Some(c) = self.creature_mut(id) {
                c.task = goes_on.then_some(task);
            }
        }
        self.carry_held();
    }

    /// `None` se il compito non si può più finire.
    fn step(&mut self, id: u32, task: &mut Task) -> Option<()> {
        let target = self.things.get(&task.target).map(|t| t.position);
        let t = self.things.get_mut(&id)?;
        let c = t.creature.as_mut()?;
        let step = *task.steps.front()?;
        let begun = std::mem::replace(&mut task.begun, true);
        match step {
            Step::Approach => {
                let (to, reach) = (target?, c.reach());
                let (x, z) = (to[0] - t.position[0], to[2] - t.position[2]);
                let far = x.hypot(z);
                if (far - reach).abs() < reach * SLACK {
                    t.walk = None;
                    task.next();
                    return Some(());
                }
                // Il bersaglio può spostarsi: la meta si ricalcola ogni volta.
                let k = 1.0 - reach / far.max(0.01);
                let to = [t.position[0] + x * k, to[1], t.position[2] + z * k];
                match &mut t.walk {
                    Some(walk) => walk.to = to,
                    None => t.walk = Some(Walk { to, time: 0.0 }),
                }
            }
            Step::Turn => {
                let to = target?;
                let (x, z) = (to[0] - t.position[0], to[2] - t.position[2]);
                if !begun {
                    // La mano scende a 45 gradi dalla direzione dello sguardo.
                    let long = x.hypot(z).max(0.01) * std::f32::consts::SQRT_2;
                    c.toward = Some([(x - z) / long, (x + z) / long]);
                } else if c.toward.is_none() {
                    task.next();
                }
            }
            Step::Do(deed) => {
                let (name, share) = deed.clip();
                let clip = format!("{}/{name}", c.model);
                let seconds = self.clips.get(&clip).map(|c| c.seconds);
                if !begun && seconds.is_some() {
                    let mut act = once(clip.clone());
                    if deed == Deed::Sleep {
                        act.loops = -1.0;
                    }
                    t.act = Some(act);
                }
                let playing = t.act.as_ref().filter(|a| a.clip == clip).map(|a| a.time);
                let over = playing.is_none();
                let half = playing.zip(seconds).is_some_and(|(t, s)| t >= s * share);
                if (over || half) && !std::mem::replace(&mut task.done, true) {
                    self.accomplish(id, task.target, deed);
                }
                // Chi dorme smette solo quando glielo dicono.
                if over && deed != Deed::Sleep {
                    task.next();
                }
            }
        }
        Some(())
    }

    fn accomplish(&mut self, id: u32, target: u32, deed: Deed) {
        match deed {
            Deed::Take => {
                if let Some(t) = self.things.get_mut(&target) {
                    (t.holder, t.carried, t.walk, t.act) = (Some(id), true, None, None);
                    if let Some(c) = self.creature_mut(id) {
                        c.holding = Some(target);
                    }
                }
            }
            Deed::Graze => {
                if let Some(t) = self.things.get_mut(&target) {
                    t.growth = (t.growth - MEAL).max(0.0);
                }
            }
            Deed::Eat => {
                let held = self.creature_mut(id).and_then(|c| c.holding.take());
                if let Some(held) = held {
                    self.remove(held);
                }
            }
            Deed::PutDown => self.drop_held(id),
            Deed::Doze | Deed::Sleep => {}
        }
    }

    fn drop_held(&mut self, id: u32) {
        let held = self.creature_mut(id).and_then(|c| c.holding.take());
        if let Some(t) = held.and_then(|h| self.things.get_mut(&h)) {
            (t.holder, t.carried) = (None, false);
            let [x, _, z] = t.position;
            if let Some(ground) = &self.ground {
                t.position[1] = ground(x, z);
            }
        }
    }

    /// Chi è in mano a una creatura la segue; se lei sparisce torna libero.
    fn carry_held(&mut self) {
        let held = |(&id, t): (&u32, &Thing)| Some((id, t.holder?));
        let held: Vec<_> = self.things.iter().filter_map(held).collect();
        for (id, holder) in held {
            let holding = |t: &&Thing| t.creature.as_ref().is_some_and(|c| c.holding == Some(id));
            let at = self.things.get(&holder).filter(holding).map(|t| {
                let c = t.creature.as_ref();
                let (reach, high) = c.map_or((0.0, 0.0), |c| (c.reach(), c.height()));
                t.place([-reach * 0.25, high * 0.6, -reach * 0.25])
            });
            if let Some(t) = self.things.get_mut(&id) {
                match at {
                    Some(at) => t.position = at,
                    None => (t.holder, t.carried) = (None, false),
                }
            }
        }
    }

    /// Una creatura smette di fare ciò che stava facendo.
    pub(crate) fn interrupt(&mut self, id: u32) {
        if let Some(t) = self.things.get_mut(&id) {
            (t.act, t.walk) = (None, None);
            if let Some(c) = &mut t.creature {
                c.task = None;
            }
        }
    }

    pub(crate) fn tether(&self, id: u32) -> Option<Tether> {
        self.creature(id)?.tether
    }

    /// Che cosa sta facendo, con il numero degli script; zero se niente.
    pub(crate) fn action(&self, id: u32) -> Value {
        let task = self.creature(id).and_then(|c| c.task.as_ref());
        Value::int(task.map_or(0, |t| t.action as i32))
    }

    pub(crate) fn held_by(&self, id: u32) -> Option<u32> {
        self.creature(id)?.holding
    }
}

fn once(clip: String) -> Act {
    Act {
        clip,
        time: 0.0,
        loops: 1.0,
    }
}
