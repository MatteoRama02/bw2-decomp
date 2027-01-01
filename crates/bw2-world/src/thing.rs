//! Oggetti e personaggi creati dagli script.

use crate::{fire::Blaze, town::Trade, Creature, Pick, Placed, Vec3};
use bw2_script::vm::Value;
use std::collections::{BTreeMap, HashMap};

/// Proprietà il cui valore iniziale non è zero.
pub(crate) const HEALTH: u32 = 1;
const ANGLE: u32 = 2;
/// Gradi di cui è inclinato in avanti e di lato: 90 è coricato.
pub(crate) const PITCH: u32 = 3;
const ROLL: u32 = 4;
/// Lanciato, travolto o in caduta.
const FLYING: u32 = 5;
/// Vero per chi è in acqua: gli script gli tolgono salute finché affoga.
pub(crate) const IN_WATER: u32 = 6;
pub(crate) const IN_HAND: u32 = 9;
pub(crate) const SCALE: u32 = 8;
/// Avanzamento della costruzione, da 0 a 1.
pub(crate) const BUILT: u32 = 23;
pub(crate) const SPEED: u32 = 12;
/// Altezza sul terreno.
const ALTITUDE: u32 = 25;
const MARKER: u32 = 1;
pub(crate) const ABODE: u32 = 2;
pub(crate) const VILLAGER: u32 = 4;
pub(crate) const CHILD: u32 = 5;
pub(crate) const ANIMAL: u32 = 6;
pub(crate) const MOBILE: u32 = 8;
pub(crate) const RESOURCE: u32 = 16;
pub(crate) const TOWN: u32 = 9;
pub(crate) const TREE: u32 = 22;
pub(crate) const ROCK: u32 = 33;
pub(crate) const ORE_ROCK: u32 = 34;
pub(crate) const FIELD: u32 = 35;
/// Bandiera di chi emigra.
pub(crate) const FLAG: u32 = 65;
/// Bandiera di un plotone o di un'Armeria.
pub(crate) const BANNER: u32 = 58;
/// Tipo assegnato qui ai plotoni: quello del gioco non è noto.
pub(crate) const PLATOON: u32 = u32::MAX - 2;
/// Anta di una porta.
pub(crate) const LEAF: u32 = u32::MAX - 3;
/// Proprietà di quasi tutto: il giocatore a cui appartiene.
pub(crate) const OWNER: u32 = 22;
/// Una catapulta, e un pezzo di mura che gli script hanno cercato: numeri nostri.
pub const ENGINE: u32 = u32::MAX - 4;
pub(crate) const WALL: u32 = u32::MAX - 5;
/// Secondi che un albero tagliato impiega a cadere.
const FALL: f32 = 1.6;
/// Tipo assegnato qui agli effetti: quello del gioco non è noto.
const EFFECT: u32 = u32::MAX;
const SCROLL: u32 = u32::MAX - 1;
/// Gli script misurano la velocità in unità per turno, e i turni sono dieci al secondo.
pub(crate) const TURNS: f32 = 10.0;
/// Passo di chi cammina, in unità al secondo: quello dell'animazione maschile normale.
pub(crate) const WALK_SPEED: f32 = 1.4;
/// Di chi corre: segue il passo dell'animazione.
pub(crate) const RUN_SPEED: f32 = 5.5;
/// Gli script danno agli oggetti una quota imprecisa, a volte metri sotto il terreno.
/// Chi è sepolto sale in superficie; chi è sospeso scende solo se manca meno di così,
/// altrimenti sta su qualcos'altro.
const SETTLE: f32 = 1.5;

/// Attrezzo in mano, dedotto dall'animazione che lo accompagna; 47 è la mano vuota.
pub(crate) fn tool(number: u32) -> Option<&'static str> {
    Some(match number {
        0 => "m_genericaxe",
        3 => "m_genericsaw",
        6 => "m_generichammer",
        7 => "m_genericsledgehammer",
        8 => "m_genericscythe",
        _ => return None,
    })
}

/// Animazioni in coppia di cui si è capito il nome: la prima dal lavoro del procreatore, le
/// altre perché sono le uniche fatte per la scena in cui compaiono.
pub(crate) fn paired(number: u32) -> Option<[&'static str; 2]> {
    Some(match number {
        0 => ["a_p_breeding1_a", "a_p_breeding1_b"],
        10 => [
            "a_p_l1eliothrow_chatting_anrgy_paired_a",
            "a_p_l1eliothrow_chatting_anrgy_paired_b",
        ],
        20 => [
            "a_p_l1eloi_patting_onback_paired_a",
            "a_p_l1eloi_patting_onback_paired_b",
        ],
        _ => return None,
    })
}

/// Effetti indicati con un numero di cui si conosce il nome.
///
/// 306: il suo cerchio ha raggio 5 e gli script lo ingrandiscono di 5,5 attorno a un'area di
/// raggio 27,5.
///
/// 325 è solo probabile: segna i punti da raggiungere, e il nome vuol dire proprio questo.
pub(crate) fn numbered_effect(number: u32) -> Option<&'static str> {
    Some(match number {
        306 => "gp_s_area.ves",
        325 => "gp_s_script_target.ves",
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ClipInfo {
    pub seconds: f32,
    /// Strada percorsa in un ciclo, nelle unità del modello.
    pub distance: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Act {
    pub clip: String,
    /// Secondi di animazione già visti.
    pub time: f32,
    /// Ripetizioni; un numero negativo vuol dire senza fine.
    pub loops: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Walk {
    pub to: Vec3,
    pub time: f32,
}

/// Che cosa ha toccato un oggetto in volo.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Hits {
    pub land: bool,
    pub thing: Option<u32>,
}

/// Un effetto visivo: fuoco, fumo, luce.
#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    pub name: String,
    pub strength: f32,
    /// Colore e opacità aggiunti dallo script, da 0 a 1.
    pub tint: [f32; 4],
    /// Istante in cui finisce.
    pub(crate) ends: Option<f32>,
    /// Oggetto a cui è attaccato.
    pub(crate) host: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct Thing {
    pub kind: u32,
    pub sub_kind: u32,
    pub position: Vec3,
    /// Direzione dello sguardo sul piano, lunga 1.
    pub facing: [f32; 2],
    /// Modello scelto dallo script al posto di quello normale.
    pub mesh: Option<String>,
    /// Animazione usata al posto del passo normale.
    pub gait: Option<String>,
    /// Tolto dal mondo, ma non cancellato.
    pub limbo: bool,
    pub effect: Option<Effect>,
    /// In mano o in volo.
    pub(crate) carried: bool,
    /// Uno script vieta di prenderlo.
    pub(crate) fixed: bool,
    /// Uno script vieta che si sposti.
    pub(crate) rooted: bool,
    /// Velocità in volo.
    pub(crate) flying: Option<f32>,
    /// Riga dei testi da mostrare a chi lo indica.
    pub title: Option<usize>,
    /// Attrezzo in mano.
    pub tool: Option<&'static str>,
    /// Pezzi uguali di cui è fatto, rispetto alla posizione; vuoto se è uno solo.
    pub copies: Vec<Vec3>,
    pub(crate) door: Option<Vec3>,
    /// Altezza del raccolto, da 0 a 1.
    pub(crate) growth: f32,
    /// Secondi dall'inizio della caduta.
    pub(crate) fall: Option<f32>,
    /// Quantità depositate, per tipo di risorsa.
    pub(crate) stock: BTreeMap<u32, f32>,
    /// Finché è com'era sull'isola lo disegna l'isola.
    pub(crate) still: Option<Vec<Placed>>,
    pub(crate) home: Vec3,
    /// Uno script lo ha già cercato e trovato.
    pub(crate) called: bool,
    /// Uno script vieta di danneggiarlo.
    pub(crate) safe: bool,
    /// Uno script vieta che prenda fuoco, o che il fuoco gli faccia male.
    pub(crate) fireproof: bool,
    pub(crate) unscathed: bool,
    pub(crate) blaze: Option<Blaze>,
    /// Colpito abbastanza forte da rovinarsi.
    pub(crate) damaged: bool,
    /// Dall'ultima volta che è stato preso o lanciato.
    pub(crate) hits: Hits,
    /// Spinta data da uno script, finché chi simula la fisica non la raccoglie.
    pub(crate) launch: Option<Vec3>,
    /// Aspetto alternativo scelto dallo script.
    pub variant: Option<u32>,
    pub(crate) anim_speed: f32,
    pub(crate) properties: BTreeMap<u32, Value>,
    pub(crate) act: Option<Act>,
    pub(crate) walk: Option<Walk>,
    pub creature: Option<Creature>,
    /// Creatura che lo tiene in mano.
    pub holder: Option<u32>,
    pub(crate) town: Option<u32>,
    pub(crate) building: Option<u32>,
    pub(crate) trade: Option<Trade>,
    /// Plotone di cui è soldato.
    pub(crate) platoon: Option<u32>,
    /// Cantiere di cui è la catasta.
    pub(crate) serves: Option<u32>,
    /// Lo comanda uno script: da solo non fa niente.
    pub(crate) scripted: bool,
    /// Quando è nato, finché è un bambino.
    pub(crate) born: Option<f32>,
}

impl Thing {
    pub(crate) fn new(kind: u32, sub_kind: u32, position: Vec3) -> Self {
        Self {
            kind,
            sub_kind,
            position,
            facing: [0.0, -1.0],
            mesh: None,
            gait: None,
            limbo: false,
            effect: None,
            carried: false,
            fixed: false,
            rooted: false,
            flying: None,
            title: None,
            tool: None,
            copies: Vec::new(),
            door: None,
            growth: 1.0,
            fall: None,
            stock: BTreeMap::new(),
            still: None,
            home: position,
            called: false,
            safe: false,
            fireproof: false,
            unscathed: false,
            blaze: None,
            damaged: false,
            hits: Hits::default(),
            launch: None,
            variant: None,
            anim_speed: 1.0,
            properties: BTreeMap::new(),
            act: None,
            walk: None,
            creature: None,
            holder: None,
            town: None,
            building: None,
            trade: None,
            platoon: None,
            serves: None,
            scripted: false,
            born: None,
        }
    }

    pub fn effect(name: &str, position: Vec3, scale: f32) -> Self {
        let mut thing = Self::new(EFFECT, 0, position);
        thing.properties.insert(SCALE, Value::float(scale));
        thing.effect = Some(Effect {
            name: name.to_owned(),
            strength: 1.0,
            tint: [1.0; 4],
            ends: None,
            host: None,
        });
        thing
    }

    /// Pergamena da cliccare: di bronzo, d'argento o d'oro.
    pub(crate) fn scroll(metal: u32, position: Vec3) -> Self {
        let metal = match metal {
            1 => "bronze",
            2 => "silver",
            _ => "gold",
        };
        let mut thing = Self::effect(&format!("gp_s_scroll_{metal}.ves"), position, 1.0);
        thing.kind = SCROLL;
        thing.mesh = Some(format!("m_scroll_{metal}"));
        thing
    }

    /// Come si afferra, se si può.
    pub fn pickable(&self) -> Option<Pick> {
        let free = !(self.fixed || self.rooted || self.limbo || self.holder.is_some());
        self.body().filter(|_| free)
    }

    /// Come si comporta quando si muove da solo, anche se nessuno può prenderlo.
    pub fn body(&self) -> Option<Pick> {
        match self.kind {
            VILLAGER | CHILD => Some(Pick::Person),
            ANIMAL => Some(Pick::Animal),
            MOBILE | ROCK | ORE_ROCK | FLAG | BANNER => Some(Pick::Object),
            // Un albero abbattuto resta dov'è.
            TREE if self.fall.is_none() => Some(Pick::Tree),
            _ => None,
        }
    }

    pub fn is_dead(&self) -> bool {
        self.is_person() && self.property(HEALTH).as_f32() <= 0.0
    }

    /// Vero per le bandiere: quella di chi emigra e quelle dell'esercito.
    pub fn is_flag(&self) -> bool {
        matches!(self.kind, FLAG | BANNER)
    }

    pub fn is_scroll(&self) -> bool {
        self.kind == SCROLL
    }

    pub fn is_person(&self) -> bool {
        matches!(self.kind, VILLAGER | CHILD)
    }

    pub(crate) fn settle(&mut self, ground: f32) {
        if self.kind != MARKER && self.position[1] - ground < SETTLE {
            self.position[1] = ground;
        }
    }

    /// Parte che sporge dal terreno, da 0 a 1: case in costruzione e raccolti.
    pub fn rise(&self) -> f32 {
        let built = self.properties.get(&BUILT).map_or(1.0, |v| v.as_f32());
        // Di un cantiere si vedono almeno le fondamenta.
        let least = if self.is_site() { 0.12 } else { 0.0 };
        (built * self.growth).clamp(least, 1.0)
    }

    /// Quanto è caduto, in radianti: accelera fino a terra.
    pub fn lean(&self) -> f32 {
        let t = self.fall.map_or(0.0, |t| (t / FALL).min(1.0));
        t * t * std::f32::consts::FRAC_PI_2
    }

    /// Inclinazione chiesta dagli script, in radianti: in avanti e di lato.
    pub fn tilt(&self) -> [f32; 2] {
        [PITCH, ROLL].map(|id| self.property(id).as_f32().to_radians())
    }

    pub(crate) fn falling(&self) -> bool {
        self.fall.is_some()
    }

    /// Lo disegna ancora l'isola.
    pub fn is_still(&self) -> bool {
        self.still.is_some()
    }

    pub(crate) fn stored(&self, resource: u32) -> f32 {
        self.stock.get(&resource).copied().unwrap_or(0.0)
    }

    /// Deposita una risorsa e restituisce quanta ne ha accettata. I mucchi crescono con lei.
    pub(crate) fn store(&mut self, resource: u32, amount: f32) -> f32 {
        let held = self.stock.entry(resource).or_default();
        *held = (*held + amount).max(0.0);
        if self.kind == RESOURCE || self.kind == MOBILE {
            // Misure scelte a occhio: i due modelli hanno dimensioni molto diverse.
            let full = |r| if r == 0 { 40000.0 } else { 600.0 };
            let all = self.stock.iter().map(|(&r, held)| held / full(r));
            let scale = all.sum::<f32>().cbrt().min(1.5);
            self.properties.insert(SCALE, Value::float(scale));
        }
        amount
    }

    pub(crate) fn forget_speed(&mut self) {
        self.properties.remove(&SPEED);
    }

    /// Punto del mondo indicato rispetto all'oggetto e alla sua direzione.
    pub(crate) fn place(&self, [x, y, z]: Vec3) -> Vec3 {
        let (sin, cos) = (self.facing[0], -self.facing[1]);
        let p = self.position;
        [p[0] + x * cos - z * sin, p[1] + y, p[2] + x * sin + z * cos]
    }

    pub(crate) fn property(&self, id: u32) -> Value {
        match (id, self.flying) {
            (FLYING, _) => return Value::bool(self.flying.is_some()),
            // In volo la velocità è in unità al secondo.
            (SPEED, Some(speed)) => return Value::float(speed),
            _ => {}
        }
        if let (SCALE, Some(c)) = (id, &self.creature) {
            return Value::float(c.growth());
        }
        self.properties.get(&id).copied().unwrap_or(match id {
            HEALTH | SCALE => Value::float(1.0),
            SPEED => Value::float(WALK_SPEED / TURNS),
            ANGLE => Value::float(self.facing[0].atan2(-self.facing[1]).to_degrees()),
            _ => Value::ZERO,
        })
    }

    pub(crate) fn set_property(&mut self, id: u32, value: Value, ground: Option<f32>) {
        match id {
            // Di una creatura è la crescita: l'isola 1 la porta a 0,23 e la 3 riparte da 0,3.
            SCALE if self.creature.is_some() => {
                if let Some(c) = &mut self.creature {
                    c.grow(value.as_f32());
                }
                return;
            }
            // Non resta memorizzato: lo sguardo può cambiare anche camminando.
            ANGLE => {
                let (sin, cos) = value.as_f32().to_radians().sin_cos();
                self.facing = [sin, -cos];
                return;
            }
            // Gli script aggiungono un po' alla volta e poi aspettano esattamente 1.
            BUILT => {
                let built = Value::float(value.as_f32().min(1.0));
                self.properties.insert(id, built);
                return;
            }
            ALTITUDE => {
                let old = self.property(ALTITUDE).as_f32();
                let ground = ground.unwrap_or(self.position[1] - old);
                self.position[1] = ground + value.as_f32();
            }
            _ => {}
        }
        self.properties.insert(id, value);
    }

    /// Velocità di chi cammina, in unità al secondo.
    pub fn speed(&self) -> f32 {
        let own = self.creature.as_ref().and_then(Creature::speed);
        if let Some(own) = own.filter(|_| !self.properties.contains_key(&SPEED)) {
            return own;
        }
        self.property(SPEED).as_f32() * TURNS
    }

    pub fn scale(&self) -> f32 {
        match &self.creature {
            Some(c) => c.scale(),
            None => self.property(SCALE).as_f32(),
        }
    }

    /// Animazione chiesta dallo script, con i secondi già trascorsi.
    pub fn animation(&self) -> Option<(&str, f32)> {
        self.act.as_ref().map(|a| (a.clip.as_str(), a.time))
    }

    /// Da quanti secondi cammina, se sta camminando.
    pub fn walking(&self) -> Option<f32> {
        self.walk.as_ref().map(|w| w.time)
    }

    pub(crate) fn busy(&self) -> bool {
        self.walk.is_some()
            || self.act.as_ref().is_some_and(|a| a.loops >= 0.0)
            || (self.creature.as_ref()).is_some_and(|c| c.toward.is_some() || c.task.is_some())
    }

    pub(crate) fn face(&mut self, to: Vec3) {
        let (x, z) = (to[0] - self.position[0], to[2] - self.position[2]);
        let length = x.hypot(z);
        if length > 1e-3 {
            self.facing = [x / length, z / length];
        }
    }

    pub(crate) fn advance(
        &mut self,
        dt: f32,
        clips: &HashMap<String, ClipInfo>,
        ground: Option<&dyn Fn(f32, f32) -> f32>,
    ) {
        if let Some(t) = &mut self.fall {
            *t += dt;
        }
        if let Some(c) = &mut self.creature {
            c.advance(dt, &mut self.facing);
        }
        if let Some(a) = &mut self.act {
            a.time += dt * self.anim_speed;
            let seconds = clips.get(&a.clip).map_or(0.0, |c| c.seconds);
            if a.loops >= 0.0 && a.time >= seconds * a.loops {
                self.act = None;
            }
        }
        if let Some(w) = self.walk.as_mut().filter(|_| !self.carried) {
            w.time += dt * self.anim_speed;
            let to = w.to;
            self.face(to);
            let (x, z) = (to[0] - self.position[0], to[2] - self.position[2]);
            let (left, step) = (x.hypot(z), self.speed() * dt);
            if left <= step {
                self.position = to;
                self.walk = None;
            } else {
                self.position[0] += self.facing[0] * step;
                self.position[2] += self.facing[1] * step;
                self.position[1] = match ground {
                    Some(ground) => ground(self.position[0], self.position[2]),
                    None => self.position[1] + (to[1] - self.position[1]) * step / left,
                };
            }
        }
    }
}
