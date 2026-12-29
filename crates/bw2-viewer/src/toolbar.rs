//! Dove stanno sullo schermo i pezzi della Barra strumenti, con la grafica originale.
//!
//! Le misure sono in punti di uno schermo alto 600, come nei disegni del gioco; la disposizione
//! è ricostruita dai pezzi e dalle frasi del tutorial.

use bw2_formats::text::Line;
use bw2_world::{
    toolbar::{
        Button, BUILD, CREATURE, FOR_SALE, MIRACLES, OBJECTIVES, OWNED, STATISTICS, TRIBUTES,
    },
    World,
};
use std::collections::HashMap;

pub const HEIGHT: f32 = 600.0;
/// Altezza della barra, delle linguette e della scheda dei Tributi.
const BAR: f32 = 80.0;
const TAB: [f32; 2] = [35.0, 26.0];
const CARD: [f32; 2] = [370.0, 173.0];
/// Bordo sinistro delle linguette, dopo il pulsante.
const LEFT: f32 = 70.0;
/// Larghezza di una voce, uguale nei disegni.
const ITEM: [f32; 2] = [96.0, 64.0];

const SHEET: &str = "menutoolbar000.dds";
const ICONS: [&str; 2] = ["tributes_icons000.dds", "tributes_icons001.dds"];
const HAMMERS: &str = "buildmenu_icons002.dds";
/// File da tenere pronti, con il lato in punti.
pub const FILES: [(&str, f32); 4] = [
    (SHEET, 1024.0),
    (ICONS[0], 1024.0),
    (ICONS[1], 1024.0),
    (HAMMERS, 512.0),
];

const DARK: [f32; 4] = [0.10, 0.07, 0.04, 1.0];
const FAINT: [f32; 4] = [0.35, 0.30, 0.26, 1.0];

/// Come si allinea un testo rispetto al suo punto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    /// File e riquadro, in punti del disegno.
    Image(&'static str, [f32; 4]),
    /// Testo, altezza di una riga e larghezza a cui va a capo.
    Text(String, f32, Align, f32),
}

/// Un pezzo della barra: riquadro da in alto a sinistra, aspetto e tinta.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub rect: [f32; 4],
    pub look: Look,
    pub tint: [f32; 4],
}

/// Una zona che risponde al clic; senza pulsante lo ferma soltanto.
pub type Zone = ([f32; 4], Option<Button>);

#[derive(Clone, Default)]
pub struct Bar {
    pub pieces: Vec<Piece>,
    zones: Vec<Zone>,
    /// Altezza coperta in basso, come parte dello schermo: i sottotitoli stanno sopra.
    pub cover: f32,
}

/// Numero del testo di ogni voce dei Tributi, nell'ordine in cui le numerano gli script.
fn caption(artefact: u32) -> Option<u32> {
    const BUILDINGS: [u32; 35] = [
        11, 1, 15, 20, 35, 43, 2, 3, 23, 0, 48, 19, 0, 5, 4, 52, 58, 62, 0, 38, 36, 50, 51, 49, 21,
        22, 24, 61, 16, 39, 56, 8, 40, 12, 53,
    ];
    let number = match artefact {
        0..=34 => BUILDINGS[artefact as usize],
        35 => 69,
        36 => 68,
        37 => 70,
        40 => 67,
        42 => 44,
        46 => 46,
        49 => 60,
        51 => 55,
        52 => 37,
        53 => 57,
        54 => 54,
        55 => 47,
        56 => 59,
        57 => 66,
        58 => 9,
        59 => 7,
        60 => 10,
        61..=64 => 31,
        65..=68 => 32,
        69..=72 => 34,
        73..=76 => 33,
        97..=104 => [17, 41, 18, 42, 26, 27, 25, 45][artefact as usize - 97],
        106..=108 => artefact - 78,
        109 => 13,
        110 => 14,
        111..=113 => artefact - 48,
        114..=127 => artefact - 43,
        _ => 0,
    };
    (number != 0).then_some(number)
}

/// Prima delle tre figure di una voce: normale, evidenziata e grigia. I disegni seguono la
/// tabella dei prezzi, saltando ciò che non si compra.
fn drawing(artefact: u32) -> Option<u32> {
    Some(match artefact {
        0..=8 => artefact * 3,
        10 | 11 => artefact * 3 - 3,
        13..=17 => artefact * 3 - 6,
        19..=33 => artefact * 3 - 9,
        // Le porte fortificate hanno la figura delle altre.
        34 => 90,
        35..=37 => artefact * 3 - 12,
        40 => 102,
        42 => 105,
        46 => 108,
        49 => 111,
        51 => 114,
        52 => 117,
        53 => 120,
        54 | 55 => artefact * 3 - 39,
        56 => 129,
        57 => 131,
        58..=60 => artefact * 3 - 40,
        61..=64 => 143,
        65..=68 => 146,
        69..=72 => 149,
        73..=76 => 152,
        97..=104 => artefact * 3 - 136,
        106..=113 => artefact * 3 - 139,
        // I tomi hanno due sole figure.
        114..=127 => artefact * 2 - 25,
        _ => return None,
    })
}

fn icon(artefact: u32, shade: u32) -> Option<Look> {
    let cell = drawing(artefact)? + shade;
    let (file, cell) = (cell / 160, cell % 160);
    let (column, row) = ((cell / 16) as f32, (cell % 16) as f32);
    let [w, h] = ITEM;
    let file = ICONS.get(file as usize)?;
    Some(Look::Image(file, [column * w, row * h, w, h]))
}

/// Riquadri delle linguette: a riposo e scelta.
const TABS: [[[f32; 2]; 2]; 6] = [
    [[113.0, 990.0], [178.0, 666.0]],
    [[600.0, 370.0], [600.0, 454.0]],
    [[481.0, 621.0], [481.0, 705.0]],
    [[178.0, 918.0], [481.0, 593.0]],
    [[178.0, 806.0], [178.0, 890.0]],
    [[565.0, 621.0], [565.0, 705.0]],
];

/// Un numero con i punti delle migliaia.
fn grouped(value: f32) -> String {
    let digits = format!("{value:.0}");
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

impl Bar {
    fn image(&mut self, rect: [f32; 4], file: &'static str, from: [f32; 4]) {
        self.pieces.push(Piece {
            rect,
            look: Look::Image(file, from),
            tint: [1.0; 4],
        });
    }

    fn text(&mut self, at: [f32; 2], text: String, line: f32, align: Align, width: f32) {
        self.pieces.push(Piece {
            rect: [at[0], at[1], 0.0, 0.0],
            look: Look::Text(text, line, align, width),
            tint: DARK,
        });
    }

    fn icon(&mut self, rect: [f32; 4], artefact: u32, shade: u32) {
        self.pieces.extend(icon(artefact, shade).map(|look| Piece {
            rect,
            look,
            tint: [1.0; 4],
        }));
    }

    /// Che cosa c'è sotto un punto; `None` se non c'è la barra.
    pub fn under(&self, [x, y]: [f32; 2]) -> Option<Option<Button>> {
        let inside = |[a, b, w, h]: [f32; 4]| x >= a && x < a + w && y >= b && y < b + h;
        let hit = self.zones.iter().rfind(|(r, _)| inside(*r));
        hit.map(|(_, button)| *button)
    }

    /// Centro di un pulsante, per le prove senza finestra.
    pub fn centre(&self, button: Button) -> Option<[f32; 2]> {
        let zone = self.zones.iter().find(|(_, b)| *b == Some(button));
        zone.map(|([x, y, w, h], _)| [x + w / 2.0, y + h / 2.0])
    }
}

/// Dalle coordinate da -1 a 1 a quelle della barra.
pub fn point([x, y]: [f32; 2], aspect: f32) -> [f32; 2] {
    [(x + 1.0) / 2.0 * HEIGHT * aspect, (1.0 - y) / 2.0 * HEIGHT]
}

pub struct Words<'a> {
    pub lines: &'a [Line],
    /// Riga di ogni testo, per nome.
    pub names: &'a HashMap<String, usize>,
}

impl Words<'_> {
    fn get(&self, name: &str) -> Option<&str> {
        let line = self.lines.get(*self.names.get(name)?)?;
        Some(line.text.trim())
    }

    fn title(&self, artefact: u32) -> &str {
        let title = caption(artefact)
            .and_then(|n| self.get(&format!("BW2T_INTERFACE_TOOLBAR_TRIBUTE_{n:02}_TITLE")));
        title.unwrap_or("?")
    }
}

/// Dispone la barra su uno schermo con queste proporzioni.
pub fn lay_out(world: &World, words: &Words, objectives: &[String], aspect: f32) -> Bar {
    let mut bar = Bar::default();
    if !world.toolbar_visible() {
        return bar;
    }
    let state = &world.toolbar;
    let wide = HEIGHT * aspect;
    // Ciò che uno script indica si accende e si spegne.
    let blink = |b: Button| state.highlighted(b) && (world.now() * 2.5).fract() < 0.5;
    if state.open {
        let top = HEIGHT - BAR;
        bar.cover = BAR + TAB[1];
        bar.image([0.0, top, wide, BAR], SHEET, [0.0, 0.0, 799.0, 80.0]);
        bar.zones.push(([0.0, top, wide, BAR], None));
        for (i, shapes) in TABS.iter().enumerate() {
            let button = Button::Tab(i);
            let lit = (state.tab == i) != blink(button);
            let [x, y] = shapes[usize::from(lit)];
            let rect = [LEFT + i as f32 * 37.0, top - TAB[1], TAB[0], TAB[1]];
            bar.image(rect, SHEET, [x, y, TAB[0], TAB[1]]);
            bar.zones.push((rect, Some(button)));
        }
        match state.tab {
            BUILD => plans(&mut bar, world, words, wide),
            TRIBUTES => tributes(&mut bar, world, words, wide, blink(Button::Buy)),
            tab => notes(&mut bar, world, tab, objectives, wide),
        }
    }
    let size = if blink(Button::Opener) { 56.0 } else { 48.0 };
    let (x, y) = (35.0 - size / 2.0, HEIGHT - 40.0 - size / 2.0);
    bar.image([x, y, size, size], SHEET, [7.0, 942.0, 51.0, 51.0]);
    let hammer = [x - size * 0.03, y + size * 0.15, size * 1.05, size * 0.7];
    bar.image(hammer, HAMMERS, [96.0, 64.0, 96.0, 64.0]);
    bar.zones.push(([x, y, size, size], Some(Button::Opener)));
    bar
}

fn plans(bar: &mut Bar, world: &World, words: &Words, wide: f32) {
    let all = world.toolbar.plans();
    let step = ((wide - LEFT - 10.0) / all.len().max(1) as f32).min(100.0);
    for (i, a) in all.into_iter().enumerate() {
        let x = LEFT + i as f32 * step;
        let rect = [x, HEIGHT - BAR, step, BAR];
        let shrink = (step / ITEM[0]).min(1.0) * 0.85;
        let (w, h) = (ITEM[0] * shrink, ITEM[1] * shrink);
        bar.icon([x + (step - w) / 2.0, HEIGHT - 74.0, w, h], a, 0);
        let title = words.title(a).to_owned();
        let at = [x + step / 2.0, HEIGHT - 17.0];
        bar.text(at, title, 13.0, Align::Centre, f32::MAX);
        bar.zones.push((rect, Some(Button::Item(a))));
    }
}

fn tributes(bar: &mut Bar, world: &World, words: &Words, wide: f32, blink: bool) {
    let state = &world.toolbar;
    let all = state.catalogue();
    let (left, right) = (LEFT + 51.0, wide - 51.0);
    let centre = (left + right) / 2.0;
    let here = all.iter().position(|&a| a >= state.centre).unwrap_or(0);
    for (i, &a) in all.iter().enumerate() {
        let x = centre + (i as f32 - here as f32) * 100.0 - 50.0;
        if x < left || x + 100.0 > right {
            continue;
        }
        let Some(&known) = state.artefacts.get(a as usize) else {
            continue;
        };
        let usable = known.state == OWNED || world.can_buy(a);
        let shade = match (usable, i == here) {
            (false, _) => 2,
            (true, true) => 1,
            _ => 0,
        };
        bar.icon([x + 8.0, HEIGHT - 76.0, 84.0, 56.0], a, shade);
        if known.state == OWNED {
            let tick = [x + 60.0, HEIGHT - 76.0, 32.0, 32.0];
            bar.image(tick, ICONS[0], [960.0, 0.0, 64.0, 64.0]);
        } else if known.state == FOR_SALE || known.price > 0.0 {
            let at = [x + 50.0, HEIGHT - 18.0];
            bar.text(at, grouped(known.price), 13.0, Align::Centre, f32::MAX);
        }
        let zone = [x, HEIGHT - BAR, 100.0, BAR];
        bar.zones.push((zone, Some(Button::Item(a))));
    }
    for (x, y, button) in [(LEFT, 589.0, Button::Back), (right, 261.0, Button::Forward)] {
        let rect = [x, HEIGHT - BAR, 51.0, BAR];
        bar.image(rect, SHEET, [931.0, y, 51.0, 80.0]);
        bar.zones.push((rect, Some(button)));
    }
    let Some((&a, known)) = all
        .get(here)
        .and_then(|a| Some((a, state.artefacts.get(*a as usize)?)))
    else {
        return;
    };
    // Scheda della voce al centro: testo a sinistra, figura e prezzo a destra.
    let k = CARD[0] / 460.0;
    let (x, y) = (wide - CARD[0] - 12.0, HEIGHT - BAR - CARD[1] - 6.0);
    bar.cover = BAR + CARD[1] + 10.0;
    let card = [x, y, CARD[0], CARD[1]];
    bar.image(card, SHEET, [9.0, 94.0, 461.0, 216.0]);
    bar.zones.push((card, None));
    let title = words.title(a).to_owned();
    bar.text(
        [x + 18.0 * k, y + 14.0 * k],
        title,
        14.0,
        Align::Left,
        205.0 * k,
    );
    let about =
        caption(a).and_then(|n| words.get(&format!("BW2T_INTERFACE_TOOLBAR_TRIBUTE_{n:02}")));
    let about = about.unwrap_or_default().to_owned();
    bar.text(
        [x + 18.0 * k, y + 40.0 * k],
        about,
        11.0,
        Align::Left,
        205.0 * k,
    );
    let usable = known.state == OWNED || world.can_buy(a);
    let picture = [x + 268.0 * k, y + 22.0 * k, 160.0 * k, 107.0 * k];
    bar.icon(picture, a, if usable { 0 } else { 2 });
    let at = [x + 348.0 * k, y + 142.0 * k];
    let price = match known.state {
        OWNED => "Acquistato".to_owned(),
        FOR_SALE => grouped(known.price),
        _ if known.price <= 0.0 => String::new(),
        _ => grouped(known.price),
    };
    bar.text(at, price, 14.0, Align::Centre, f32::MAX);
    if known.state == FOR_SALE {
        let button = [x + 268.0 * k, y + 174.0 * k, 160.0 * k, 30.0 * k];
        bar.image(button, SHEET, [0.0, 805.0, 95.0, 27.0]);
        let at = [x + 348.0 * k, y + 179.0 * k];
        let buy = words.get("BW2T_INTERFACE_TOOLBAR_BUYTRIBUTE");
        let buy = buy.unwrap_or("Compra").to_owned();
        bar.text(at, buy, 14.0, Align::Centre, f32::MAX);
        if let Some(last) = bar.pieces.last_mut() {
            last.tint = match (world.can_buy(a), blink) {
                (false, _) => FAINT,
                (_, true) => [0.85, 0.35, 0.0, 1.0],
                _ => DARK,
            };
        }
        bar.zones.push((button, Some(Button::Buy)));
    }
}

/// I menu fatti solo di testo.
fn notes(bar: &mut Bar, world: &World, tab: usize, objectives: &[String], wide: f32) {
    let rows: Vec<String> = match tab {
        STATISTICS => {
            let names = ["Abitanti", "Discepoli", "Case", "Cibo", "Legno", "Minerale"];
            let row = |(name, n): (&str, usize)| format!("{name}: {}", grouped(n as f32));
            names.into_iter().zip(world.census()).map(row).collect()
        }
        OBJECTIVES => objectives.to_vec(),
        CREATURE => vec!["I ruoli della Creatura non ci sono ancora.".into()],
        MIRACLES => vec!["I Miracoli non ci sono ancora.".into()],
        _ => Vec::new(),
    };
    // Tre righe per colonna.
    let columns = rows.len().div_ceil(3).max(1);
    let step = (wide - LEFT - 20.0) / columns as f32;
    let step = if tab == STATISTICS {
        step.min(180.0)
    } else {
        step
    };
    for (i, row) in rows.into_iter().enumerate() {
        let x = LEFT + 10.0 + (i / 3) as f32 * step;
        let y = HEIGHT - BAR + 10.0 + (i % 3) as f32 * 21.0;
        bar.text([x, y], row, 16.0, Align::Left, f32::MAX);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bw2_world::toolbar::Artefact;

    fn world() -> World {
        let mut w = World::new([0.0; 3], [0.0, 0.0, 1.0]);
        let known = |i| Artefact {
            price: 40000.0,
            state: if i == 2 { OWNED } else { FOR_SALE },
            group: 1,
        };
        w.toolbar.artefacts = (0..35).map(known).collect();
        w
    }

    fn press(w: &mut World, button: Button) -> bool {
        let names = HashMap::new();
        let words = Words {
            lines: &[],
            names: &names,
        };
        let bar = lay_out(w, &words, &[], 16.0 / 9.0);
        let Some(at) = bar.centre(button) else {
            return false;
        };
        assert_eq!(bar.under(at), Some(Some(button)), "coperto");
        w.push(button);
        true
    }

    #[test]
    fn every_button_can_be_reached_and_the_island_stays_free() {
        let mut w = world();
        w.show_toolbar(false);
        assert!(
            !press(&mut w, Button::Opener),
            "gli script l'hanno nascosta"
        );
        w.show_toolbar(true);
        assert!(press(&mut w, Button::Opener));
        assert!(press(&mut w, Button::Item(2)) && w.hand.planning());
        assert!(press(&mut w, Button::Tab(TRIBUTES)));
        assert!(press(&mut w, Button::Forward) && press(&mut w, Button::Buy));
        let names = HashMap::new();
        let words = Words {
            lines: &[],
            names: &names,
        };
        let bar = lay_out(&w, &words, &[], 16.0 / 9.0);
        assert_eq!(bar.under([500.0, 200.0]), None);
        assert_eq!(point([-1.0, 1.0], 2.0), [0.0, 0.0]);
    }

    #[test]
    fn captions_and_drawings_follow_the_price_table() {
        assert_eq!(
            (caption(10), caption(15), caption(84)),
            (Some(48), Some(52), None)
        );
        assert_eq!((caption(106), caption(127)), (Some(28), Some(84)));
        assert_eq!(
            (drawing(10), drawing(15), drawing(30)),
            (Some(27), Some(39), Some(81))
        );
        assert_eq!(
            (drawing(97), drawing(106), drawing(114)),
            (Some(155), Some(179), Some(203))
        );
        assert_eq!(grouped(1234567.0), "1.234.567");
    }
}
