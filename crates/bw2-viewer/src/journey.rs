//! Il viaggio da un'isola all'altra: ogni mappa ha il suo terreno e il suo programma.

use crate::{audio::Library, play::Show, scene::Scene, Result};
use bw2_world::Baggage;
use std::path::{Path, PathBuf};

/// I file di un'isola.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Island {
    terrain: PathBuf,
    program: PathBuf,
}

/// Un file accanto a un altro, senza badare alle maiuscole: nel disco c'è `land7.ter`.
fn beside(path: &Path, name: &str, extension: &str) -> Result<PathBuf> {
    let wanted = format!("{name}.{extension}").to_lowercase();
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
    for entry in std::fs::read_dir(folder.unwrap_or(Path::new(".")))? {
        let path = entry?.path();
        let found = path.file_name().unwrap_or_default().to_string_lossy();
        if found.to_lowercase() == wanted {
            return Ok(path);
        }
    }
    Err(format!("isola {name}: manca {wanted}").into())
}

/// Nome senza cartelle né estensione, con le barre di entrambi i sistemi.
fn stem(path: &str) -> &str {
    let file = path.rsplit(['/', '\\']).next().unwrap_or_default();
    file.split_once('.').map_or(file, |f| f.0)
}

impl Island {
    pub fn new(terrain: &str, program: &str) -> Self {
        Self {
            terrain: terrain.into(),
            program: program.into(),
        }
    }

    /// L'isola indicata da `LOAD_MAP`, per esempio `./Data/Landscape/BW2/Land2.bwe`.
    fn next(&self, map: &str) -> Result<Self> {
        let name = stem(map);
        Ok(Self {
            terrain: beside(&self.terrain, name, "ter")?,
            program: beside(&self.program, name, "chl")?,
        })
    }

    /// Script da cui parte la partita: `Land1Control` e così via. I nomi degli script non badano
    /// alle maiuscole del file.
    fn control(&self) -> String {
        let name = stem(&self.program.to_string_lossy()).to_lowercase();
        format!("Land{}Control", name.trim_start_matches("land"))
    }

    /// Apre l'isola. Senza nome di script la partita comincia dal principio.
    pub fn open(&self, script: Option<&str>, baggage: Baggage) -> Result<(Scene, Show, Library)> {
        let (terrain, program) = (self.terrain.to_string_lossy(), &self.program);
        let scene = Scene::load(&terrain)?.with_actors(&terrain)?;
        let library = crate::library(&terrain);
        let control = self.control();
        let script = script.unwrap_or(&control);
        let show = Show::new(program, script, &scene, &library, baggage)?;
        Ok((scene, show, library))
    }

    /// Passa all'isola chiesta dagli script, con ciò che chi gioca si porta dietro.
    pub fn travel(&self, map: &str, show: &mut Show) -> Result<(Self, Scene, Show)> {
        let next = self.next(map)?;
        println!("si parte per {}", next.terrain.display());
        let (scene, show, _) = next.open(None, show.world().pack())?;
        Ok((next, scene, show))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_name_the_next_island() {
        assert_eq!(stem("./Data/Landscape/BW2/Land2.bwe"), "Land2");
        assert_eq!(stem(".\\data\\Land11.bwe"), "Land11");
        assert_eq!(
            Island::new("a/land7.ter", "b/land7.chl").control(),
            "Land7Control"
        );
        assert!(Island::new("a/Land1.ter", "b/Land1.chl")
            .next("Land2.bwe")
            .is_err());
    }
}
