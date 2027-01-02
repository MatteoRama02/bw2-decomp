//! L'avvio con un doppio clic: trova la copia del gioco, o chiede dov'è.

use crate::Result;
use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

const TITLE: &str = "bw2-decomp";
/// Nella cartella del gioco ci sono almeno questi file.
const NEEDED: [&str; 4] = [
    "Data/Everything.stuff",
    "Data/landscape/BW2/Land1.ter",
    "Data/landscape/BW2/Land1.bwe",
    "Scripts/BW2/Land1.chl",
];

/// Codice d'uscita quando nella cartella indicata il gioco non c'è (vedi `recomplauncher.json`).
pub const NOT_FOUND: u8 = 20;

/// La cartella che RecompLauncher riserva ai dati del programma.
fn given() -> Option<PathBuf> {
    env::var_os("RECOMPLAUNCHER_DATA")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
}

/// Dove il programma scrive: la cartella del gioco scelta e il resoconto dei guasti.
fn settings() -> Option<PathBuf> {
    if let Some(data) = given() {
        return Some(data);
    }
    let base = if cfg!(windows) {
        PathBuf::from(env::var_os("APPDATA")?)
    } else {
        Path::new(&env::var_os("HOME")?).join("Library/Application Support")
    };
    Some(base.join(TITLE))
}

/// Primo file che manca in una cartella.
fn lacking(folder: &Path) -> Option<&'static str> {
    NEEDED.into_iter().find(|f| !folder.join(f).is_file())
}

/// La cartella del gioco, anche quando se ne indica una lì vicino, come `Data`.
fn nearby(folder: &Path) -> Option<PathBuf> {
    let inside = fs::read_dir(folder).into_iter().flatten().flatten();
    let above = folder.ancestors().take(4).map(Path::to_path_buf);
    above
        .chain(inside.map(|e| e.path()).filter(|p| p.is_dir()))
        .find(|f| lacking(f).is_none())
}

/// Dove il gioco si installa di solito, e accanto al programma.
fn usual() -> Vec<PathBuf> {
    let mut all = Vec::new();
    if let Ok(exe) = env::current_exe() {
        all.extend(exe.parent().map(Path::to_path_buf));
    }
    for name in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(d) = env::var_os(name) {
            let maker = Path::new(&d).join("Lionhead Studios");
            all.push(maker.join("Black & White 2"));
            all.push(maker.join("Black and White 2"));
        }
    }
    all
}

/// La cartella indicata con `--game`.
pub fn named(folder: &str) -> Result<PathBuf> {
    let found = nearby(Path::new(folder));
    found.ok_or_else(|| format!("in questa cartella non trovo Black & White 2: {folder}").into())
}

/// Trova la cartella del gioco. `None` se chi gioca rinuncia.
pub fn game() -> Option<PathBuf> {
    let file = settings().map(|s| s.join("cartella.txt"));
    let saved = file.as_ref().and_then(|f| fs::read_to_string(f).ok());
    let saved = saved.map(|s| PathBuf::from(s.trim()));
    let known = saved.into_iter().chain(usual());
    if let Some(found) = known.into_iter().find(|f| lacking(f).is_none()) {
        return Some(found);
    }
    let mut text = "Serve una copia installata di Black & White 2: questo programma non contiene \
                    i file del gioco.\n\nNella prossima finestra indica la cartella che contiene \
                    «Data» e «Scripts»."
        .to_owned();
    loop {
        let answer = dialog(MessageLevel::Info, &text)
            .set_buttons(MessageButtons::OkCancel)
            .show();
        if answer != MessageDialogResult::Ok {
            return None;
        }
        let chosen = FileDialog::new()
            .set_title("Cartella di Black & White 2")
            .pick_folder()?;
        if let Some(found) = nearby(&chosen) {
            if let Some(file) = file {
                let kept = file.parent().map_or(Ok(()), fs::create_dir_all);
                let kept = kept.and_then(|()| fs::write(&file, found.to_string_lossy().as_bytes()));
                kept.unwrap_or_else(|e| eprintln!("cartella non ricordata: {e}"));
            }
            return Some(found);
        }
        text = format!(
            "In questa cartella non trovo il gioco:\n{}\n\nManca {}. Vuoi sceglierne un'altra?",
            chosen.display(),
            lacking(&chosen).unwrap_or_default()
        );
    }
}

/// Terreno e script della prima isola.
pub fn first(game: &Path) -> [String; 2] {
    [NEEDED[1], NEEDED[3]].map(|f| game.join(f).to_string_lossy().into_owned())
}

fn dialog(level: MessageLevel, text: &str) -> MessageDialog {
    MessageDialog::new()
        .set_level(level)
        .set_title(TITLE)
        .set_description(text)
}

pub fn complain(error: &str) {
    eprintln!("errore: {error}");
    // RecompLauncher mostra da sé perché il programma si è chiuso.
    if env::var_os("RECOMPLAUNCHER").is_some() {
        return;
    }
    dialog(MessageLevel::Error, &format!("Errore: {error}")).show();
}

/// Senza terminale un guasto non lascerebbe tracce: lo si scrive in `errore.txt`.
pub fn keep_crashes() -> Result<()> {
    let folder = settings().ok_or("cartella delle impostazioni assente")?;
    // RecompLauncher allega alle segnalazioni il `.log` più recente di `logs`.
    let file = match given() {
        Some(data) => data.join("logs/errore.log"),
        None => folder.join("errore.txt"),
    };
    fs::create_dir_all(file.parent().unwrap_or(&folder))?;
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let version = env!("CARGO_PKG_VERSION");
        let text = format!("bw2-decomp {version}, {}\n{info}\n", env::consts::OS);
        let _ = fs::write(&file, text);
        before(info);
    }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_is_found_from_a_folder_nearby() {
        let root = env::temp_dir().join(format!("bw2-launcher-{}", std::process::id()));
        let game = root.join("Black & White 2");
        for f in NEEDED {
            fs::create_dir_all(game.join(f).parent().unwrap()).unwrap();
            fs::write(game.join(f), b"").unwrap();
        }
        assert_eq!(nearby(&game), Some(game.clone()));
        assert_eq!(nearby(&game.join("Data")), Some(game.clone()));
        assert_eq!(nearby(&root), Some(game.clone()));
        assert_eq!(named(&game.to_string_lossy()).unwrap(), game);
        fs::remove_file(game.join(NEEDED[3])).unwrap();
        assert_eq!(nearby(&game), None);
        assert!(named(&game.to_string_lossy()).is_err());
        assert_eq!(lacking(&game), Some(NEEDED[3]));
        fs::remove_dir_all(&root).unwrap();
    }
}
