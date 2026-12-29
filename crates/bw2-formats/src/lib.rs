//! Archivi, contenitori e terreni di Black & White 2.

pub mod anim;
pub mod archive;
pub mod balance;
pub mod container;
pub mod creature;
pub mod demo;
pub mod effect;
pub mod font;
pub mod map;
pub mod model;
pub mod names;
pub mod rle;
pub mod sky;
pub mod sound;
pub mod terrain;
pub mod text;
pub mod walls;

use std::{fmt, io};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Truncated(&'static str),
    Invalid(String),
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Truncated(what) => write!(f, "dati incompleti: {what}"),
            Self::Invalid(why) => write!(f, "formato non valido: {why}"),
        }
    }
}
impl std::error::Error for Error {}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

pub(crate) fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

pub(crate) fn fixed_name(b: &[u8]) -> String {
    b.iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as char)
        .collect()
}
