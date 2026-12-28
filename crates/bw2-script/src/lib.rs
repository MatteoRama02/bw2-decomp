//! Formato `.chl` versione 12 (bytecode LHVM) di Black & White 2.
//! Struttura ricavata dal loader in ScriptLibraryR.dll (0x1000f680).

mod disasm;
mod natives;
mod opcode;
pub mod vm;
pub use disasm::disassemble;
pub use natives::{native, Native, VARIABLE};
pub use opcode::Opcode;

use std::fmt;

pub const MAGIC: &[u8; 4] = b"LHVM";
pub const VERSION: u32 = 12;
/// Voci della tabella fissa dei riferimenti salvata dopo i dati.
pub const REFERENCE_SLOTS: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    BadMagic,
    UnsupportedVersion(u32),
    UnexpectedEof { offset: usize },
    UnknownOpcode { index: usize, value: u32 },
    TrailingBytes { offset: usize, count: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadMagic => write!(f, "firma LHVM assente"),
            Self::UnsupportedVersion(v) => {
                write!(f, "versione {v} non supportata (attesa {VERSION})")
            }
            Self::UnexpectedEof { offset } => write!(f, "fine file inattesa a {offset:#x}"),
            Self::UnknownOpcode { index, value } => {
                write!(f, "opcode {value} sconosciuto all'istruzione {index}")
            }
            Self::TrailingBytes { offset, count } => {
                write!(f, "{count} byte non interpretati da {offset:#x}")
            }
        }
    }
}
impl std::error::Error for Error {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instruction {
    pub opcode: Opcode,
    pub access: u32,
    pub data_type: u32,
    /// Bit grezzi: intero o f32 secondo il contesto.
    pub operand: u32,
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    pub name: String,
    pub source_file: String,
    pub kind: u32,
    /// Gli indici di variabile oltre questo valore sono locali.
    pub var_offset: u32,
    pub locals: Vec<String>,
    pub entry: u32,
    pub param_count: u32,
    pub id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalValue {
    pub first: u32,
    pub second: u32,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub globals: Vec<String>,
    pub code: Vec<Instruction>,
    pub autostart: Vec<u32>,
    pub scripts: Vec<Script>,
    pub data: Vec<u8>,
    /// Coppie nell'ordine del file; sempre `REFERENCE_SLOTS`.
    pub references: Vec<[u32; 2]>,
    pub reference_counter: u32,
    pub global_values: Vec<GlobalValue>,
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let eof = Error::UnexpectedEof { offset: self.pos };
        let end = self.pos.checked_add(n).ok_or(eof.clone())?;
        let out = self.bytes.get(self.pos..end).ok_or(eof)?;
        self.pos = end;
        Ok(out)
    }
    fn u32(&mut self) -> Result<u32, Error> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    /// Stringa terminata da zero, mappata 1:1 come Latin-1 (senza perdita).
    fn string(&mut self) -> Result<String, Error> {
        let rest = &self.bytes[self.pos..];
        let n = rest
            .iter()
            .position(|&b| b == 0)
            .ok_or(Error::UnexpectedEof { offset: self.pos })?;
        self.pos += n + 1;
        Ok(rest[..n].iter().map(|&b| b as char).collect())
    }
    /// Non prealloca in base al conteggio: un file corrotto non esaurisce la RAM.
    fn list<T>(
        &mut self,
        mut f: impl FnMut(&mut Self, usize) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        let n = self.u32()? as usize;
        let mut out = Vec::new();
        for i in 0..n {
            out.push(f(self, i)?);
        }
        Ok(out)
    }
}

impl Program {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let mut r = Reader { bytes, pos: 0 };
        if r.take(4)? != MAGIC {
            return Err(Error::BadMagic);
        }
        let version = r.u32()?;
        if version != VERSION {
            return Err(Error::UnsupportedVersion(version));
        }
        let globals = r.list(|r, _| r.string())?;
        let code = r.list(|r, index| {
            let value = r.u32()?;
            Ok(Instruction {
                opcode: Opcode::from_u32(value).ok_or(Error::UnknownOpcode { index, value })?,
                access: r.u32()?,
                data_type: r.u32()?,
                operand: r.u32()?,
                line: r.u32()?,
            })
        })?;
        let autostart = r.list(|r, _| r.u32())?;
        let scripts = r.list(|r, _| {
            Ok(Script {
                name: r.string()?,
                source_file: r.string()?,
                kind: r.u32()?,
                var_offset: r.u32()?,
                locals: r.list(|r, _| r.string())?,
                entry: r.u32()?,
                param_count: r.u32()?,
                id: r.u32()?,
            })
        })?;
        let size = r.u32()? as usize;
        let data = r.take(size)?.to_vec();
        let references = (0..REFERENCE_SLOTS)
            .map(|_| Ok([r.u32()?, r.u32()?]))
            .collect::<Result<_, Error>>()?;
        let reference_counter = r.u32()?;
        let global_values = r.list(|r, _| {
            Ok(GlobalValue {
                first: r.u32()?,
                second: r.u32()?,
                name: r.string()?,
            })
        })?;
        if r.pos != bytes.len() {
            return Err(Error::TrailingBytes {
                offset: r.pos,
                count: bytes.len() - r.pos,
            });
        }
        Ok(Self {
            globals,
            code,
            autostart,
            scripts,
            data,
            references,
            reference_counter,
            global_values,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        fn u(o: &mut Vec<u8>, v: u32) {
            o.extend_from_slice(&v.to_le_bytes());
        }
        fn s(o: &mut Vec<u8>, v: &str) {
            o.extend(v.chars().map(|c| c as u8));
            o.push(0);
        }
        let mut o = MAGIC.to_vec();
        u(&mut o, VERSION);
        u(&mut o, self.globals.len() as u32);
        self.globals.iter().for_each(|g| s(&mut o, g));
        u(&mut o, self.code.len() as u32);
        for i in &self.code {
            [i.opcode as u32, i.access, i.data_type, i.operand, i.line]
                .into_iter()
                .for_each(|v| u(&mut o, v));
        }
        u(&mut o, self.autostart.len() as u32);
        self.autostart.iter().for_each(|&v| u(&mut o, v));
        u(&mut o, self.scripts.len() as u32);
        for c in &self.scripts {
            s(&mut o, &c.name);
            s(&mut o, &c.source_file);
            u(&mut o, c.kind);
            u(&mut o, c.var_offset);
            u(&mut o, c.locals.len() as u32);
            c.locals.iter().for_each(|l| s(&mut o, l));
            [c.entry, c.param_count, c.id]
                .into_iter()
                .for_each(|v| u(&mut o, v));
        }
        u(&mut o, self.data.len() as u32);
        o.extend_from_slice(&self.data);
        self.references.iter().flatten().for_each(|&v| u(&mut o, v));
        u(&mut o, self.reference_counter);
        u(&mut o, self.global_values.len() as u32);
        for g in &self.global_values {
            u(&mut o, g.first);
            u(&mut o, g.second);
            s(&mut o, &g.name);
        }
        o
    }
}
