//! La Barra strumenti: menu, linguette e Tributi da spendere.
//!
//! I numeri dei menu e dei pulsanti sono dedotti da come gli script li evidenziano e li
//! controllano nel tutorial dell'isola 3.

use crate::{building, World};

/// Menu di ciascuna linguetta: Costruzione, Statistiche, Creatura, Tributi, Miracoli, Obiettivi.
const MENUS: [u32; 6] = [0, 1, 2, 4, 5, 6];
pub const BUILD: usize = 0;
pub const STATISTICS: usize = 1;
pub const CREATURE: usize = 2;
pub const TRIBUTES: usize = 3;
pub const MIRACLES: usize = 4;
pub const OBJECTIVES: usize = 5;

/// Numeri con cui gli script evidenziano le linguette, il pulsante della barra e "Compra".
const FIRST_TAB: u32 = 14;
const OPENER: u32 = 21;
const BUYER: u32 = 22;

/// Stati di ciò che si compra.
pub const HIDDEN: u32 = 0;
pub const FOR_SALE: u32 = 1;
pub const OWNED: u32 = 2;

/// Una voce del menu Tributi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Artefact {
    pub price: f32,
    pub state: u32,
    /// Gruppo a cui appartiene; 0 per ciò che non si compra mai.
    pub group: u32,
}

/// Ciò che si può premere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// Apre e chiude la barra.
    Opener,
    Tab(usize),
    Item(u32),
    Back,
    Forward,
    Buy,
}

#[derive(Debug, Clone)]
pub struct Toolbar {
    pub present: bool,
    pub open: bool,
    /// Chi gioca può aprirla e chiuderla.
    pub(crate) free: bool,
    pub tab: usize,
    highlight: Option<u32>,
    /// Ultima linguetta premuta e quando.
    pub(crate) last: Option<(u32, f32)>,
    pub(crate) in_scenes: bool,
    /// Si possono prendere edifici dal menu Costruzione.
    pub(crate) builds: bool,
    /// Il menu Tributi si può scorrere.
    pub(crate) scrolls: bool,
    /// Voce al centro del menu Tributi.
    pub centre: u32,
    pub artefacts: Vec<Artefact>,
}

impl Default for Toolbar {
    fn default() -> Self {
        Self {
            // Le isole 1 e 2 la tolgono appena cominciano, quelle dalla 6 in poi non la
            // nominano: di suo c'è.
            present: true,
            open: false,
            free: true,
            tab: BUILD,
            highlight: None,
            last: None,
            in_scenes: false,
            builds: true,
            scrolls: true,
            centre: 0,
            artefacts: Vec::new(),
        }
    }
}

impl Toolbar {
    pub(crate) fn menu(&self) -> u32 {
        MENUS[self.tab]
    }

    pub(crate) fn show_menu(&mut self, menu: u32) {
        // I due menu della Creatura stanno sotto la stessa linguetta.
        let menu = if menu == 3 { 2 } else { menu };
        self.tab = MENUS.iter().position(|&m| m == menu).unwrap_or(self.tab);
    }

    pub(crate) fn point_at(&mut self, item: Option<u32>) {
        self.highlight = item;
    }

    /// Vero se uno script lo indica a chi gioca.
    pub fn highlighted(&self, button: Button) -> bool {
        let number = match button {
            Button::Opener => OPENER,
            Button::Buy => BUYER,
            Button::Tab(i) => FIRST_TAB + i as u32,
            _ => return false,
        };
        self.highlight == Some(number)
    }

    pub(crate) fn state(&self, artefact: u32) -> u32 {
        let known = self.artefacts.get(artefact as usize);
        known.map_or(HIDDEN, |a| a.state)
    }

    pub(crate) fn set_state(&mut self, artefact: u32, state: u32) {
        if let Some(a) = self.artefacts.get_mut(artefact as usize) {
            a.state = state;
        }
    }

    /// Voci del menu Tributi.
    pub fn catalogue(&self) -> Vec<u32> {
        let all = (0..).zip(&self.artefacts);
        all.filter(|(_, a)| a.group != 0 && a.state != HIDDEN)
            .map(|(i, _)| i)
            .collect()
    }

    /// Edifici che si possono costruire.
    pub fn plans(&self) -> Vec<u32> {
        let mine = |&k: &u32| self.builds && self.state(k) == OWNED && building::placeable(k);
        (0..building::KINDS).filter(mine).collect()
    }

    /// Porta al centro la voce che sta di tanti posti più in là.
    fn scroll(&mut self, by: isize) {
        let all = self.catalogue();
        let here = all.iter().position(|&a| a >= self.centre).unwrap_or(0);
        let last = all.len().saturating_sub(1);
        if let Some(&a) = all.get(here.saturating_add_signed(by).min(last)) {
            self.centre = a;
        }
    }
}

impl World {
    /// Vero se la barra, o almeno il suo pulsante, è sullo schermo.
    pub fn toolbar_visible(&self) -> bool {
        self.toolbar.present && (!self.widescreen || self.toolbar.in_scenes)
    }

    /// Vero se questa voce si può comprare adesso. Ciò che il motore non sa ancora usare non è
    /// in vendita, per non sprecare Tributi.
    pub fn can_buy(&self, artefact: u32) -> bool {
        let price = self.toolbar.artefacts.get(artefact as usize);
        building::placeable(artefact)
            && self.toolbar.state(artefact) == FOR_SALE
            && price.is_some_and(|a| a.price <= self.tribute)
    }

    /// Mostra o nasconde la barra, come fanno gli script.
    pub fn show_toolbar(&mut self, present: bool) {
        self.toolbar.present = present;
    }

    /// Chi gioca ha premuto qualcosa sulla barra.
    pub fn push(&mut self, button: Button) {
        if !self.toolbar_visible() {
            return;
        }
        let bar = &mut self.toolbar;
        match button {
            Button::Opener if bar.free => bar.open = !bar.open,
            Button::Opener => {}
            Button::Tab(i) if i < MENUS.len() => {
                bar.last = Some((i as u32, self.clock));
                bar.tab = i;
            }
            Button::Tab(_) => {}
            Button::Back if bar.scrolls => bar.scroll(-1),
            Button::Forward if bar.scrolls => bar.scroll(1),
            Button::Back | Button::Forward => {}
            Button::Item(a) if bar.tab == BUILD => {
                if bar.plans().contains(&a) {
                    self.draw_plan(a);
                }
            }
            Button::Item(a) if bar.scrolls => bar.centre = a,
            Button::Item(_) => {}
            Button::Buy => {
                let a = bar.centre;
                if bar.tab == TRIBUTES && self.can_buy(a) {
                    self.tribute -= self.toolbar.artefacts[a as usize].price;
                    self.toolbar.set_state(a, OWNED);
                }
            }
        }
    }

    /// Un tasto funzione apre la barra su un menu; premuto di nuovo la chiude.
    pub fn shortcut(&mut self, tab: usize) {
        if !self.toolbar_visible() || !(self.toolbar.free || self.toolbar.open) {
            return;
        }
        if self.toolbar.open && self.toolbar.tab == tab {
            self.push(Button::Opener);
            return;
        }
        self.toolbar.open = true;
        self.push(Button::Tab(tab));
    }

    /// Abitanti, Discepoli, case finite e scorte della città di chi gioca.
    pub fn census(&self) -> [usize; 6] {
        let town = self.player_town;
        let mine = || self.things.values().filter(move |t| t.town == town);
        let people = || mine().filter(|t| t.is_person() && !t.is_dead());
        let stock = |r| {
            mine()
                .filter(|t| t.building.is_some() || t.kind == crate::thing::TOWN)
                .map(|t| t.stored(r))
                .sum::<f32>()
        };
        let wild = self.fixtures.iter().filter(|f| f.town == town);
        let homes = wild.filter(|f| f.built >= 1.0).map(|f| f.building);
        let known = mine().filter(|t| t.building.is_some() && !t.is_site());
        let homes = homes.chain(known.map(|t| t.building));
        [
            people().count(),
            people().filter(|t| t.is_disciple()).count(),
            homes.filter(|k| k.is_some_and(|k| k < 5)).count(),
            stock(0) as usize,
            stock(1) as usize,
            stock(2) as usize,
        ]
    }
}
