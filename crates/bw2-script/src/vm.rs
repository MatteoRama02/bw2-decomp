//! Macchina virtuale degli script.
//!
//! Il comportamento, stranezze comprese, segue i gestori di ScriptLibraryR.dll
//! (tabella a 0x100621b0) e il suo scheduler (0x1000dcc0). Le istruzioni che nessuno
//! script usa si fermano con [`Fault::Unsupported`] invece di essere indovinate.

use crate::{Opcode, Program, Script};
use std::fmt;

pub const INT: u32 = 1;
pub const FLOAT: u32 = 2;
pub const VECTOR: u32 = 3;
pub const BOOL: u32 = 6;

/// Turni in un secondo di `SLEEP`.
pub const TURNS_PER_SECOND: f32 = 10.0;
const STACK_LIMIT: usize = 31;
/// Di quanto si può superare la fine delle variabili locali.
const OVERRUN: usize = 64;
/// Istruzioni concesse a uno script in un turno prima di considerarlo bloccato.
const STEP_LIMIT: usize = 1_000_000;

/// 32 bit grezzi con il loro tipo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Value {
    pub bits: u32,
    pub kind: u32,
}

impl Value {
    pub const ZERO: Self = Self {
        bits: 0,
        kind: FLOAT,
    };
    pub fn int(v: i32) -> Self {
        Self {
            bits: v as u32,
            kind: INT,
        }
    }
    pub fn float(v: f32) -> Self {
        Self {
            bits: v.to_bits(),
            kind: FLOAT,
        }
    }
    pub fn bool(v: bool) -> Self {
        Self {
            bits: u32::from(v),
            kind: BOOL,
        }
    }
    pub fn as_f32(self) -> f32 {
        f32::from_bits(self.bits)
    }
}

/// Come nell'originale, oltre 31 valori si perdono e da vuota si legge zero.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stack(Vec<Value>);

impl Stack {
    pub fn push(&mut self, v: Value) {
        if self.0.len() < STACK_LIMIT {
            self.0.push(v);
        }
    }
    pub fn pop(&mut self) -> Value {
        self.0.pop().unwrap_or(Value::ZERO)
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    fn pop_f32(&mut self) -> f32 {
        self.pop().as_f32()
    }
    pub fn pop_vector(&mut self) -> [f32; 3] {
        let (z, y, x) = (self.pop_f32(), self.pop_f32(), self.pop_f32());
        [x, y, z]
    }
    pub fn push_vector(&mut self, v: [f32; 3]) {
        v.iter().for_each(|c| {
            self.push(Value {
                bits: c.to_bits(),
                kind: VECTOR,
            })
        });
    }
}

/// Le funzioni del gioco chiamate dagli script: prendono gli argomenti dalla pila e vi lasciano i risultati.
pub trait Host {
    fn call(&mut self, native: u32, stack: &mut Stack);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    Unsupported {
        opcode: Opcode,
        at: usize,
    },
    BadVariable {
        index: i64,
        at: usize,
    },
    OutOfCode {
        at: usize,
    },
    /// Nessuna pausa dopo moltissime istruzioni.
    Runaway {
        script: String,
    },
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { opcode, at } => {
                write!(f, "{} non supportata a {at}", opcode.mnemonic())
            }
            Self::BadVariable { index, at } => write!(f, "variabile {index} inesistente a {at}"),
            Self::OutOfCode { at } => write!(f, "esecuzione fuori dal codice a {at}"),
            Self::Runaway { script } => write!(f, "{script} non cede mai il turno"),
        }
    }
}
impl std::error::Error for Fault {}

#[derive(Debug, Clone)]
pub struct Task<'p> {
    pub id: u32,
    pub script: &'p Script,
    pub stack: Stack,
    pc: usize,
    /// Punto da cui riprendere dopo i gestori di eccezione.
    resume: usize,
    locals: Vec<Value>,
    handlers: Vec<u32>,
    handler: usize,
    handling: bool,
    /// Script di cui si attende la fine.
    waiting: Option<u32>,
    turns: u32,
    ended: bool,
}

/// Cosa fare dopo un'istruzione.
enum Flow {
    Next,
    Goto(usize),
    /// Cede il turno e riprende da qui.
    Yield(usize),
}

pub struct Vm<'p> {
    program: &'p Program,
    /// La voce 0 è la variabile nulla.
    globals: Vec<Value>,
    tasks: Vec<Task<'p>>,
    next_id: u32,
}

impl<'p> Vm<'p> {
    pub fn new(program: &'p Program) -> Self {
        let mut globals: Vec<Value> = program
            .global_values
            .iter()
            .map(|g| Value {
                bits: g.second,
                kind: g.first,
            })
            .collect();
        globals.resize(globals.len().max(program.globals.len() + 1), Value::ZERO);
        let mut vm = Self {
            program,
            globals,
            tasks: Vec::new(),
            next_id: 1,
        };
        for &position in &program.autostart {
            vm.start_position(position, &mut Stack::default());
        }
        vm
    }

    /// Cambia una variabile globale; falso se il programma non ce l'ha.
    pub fn set_global(&mut self, name: &str, value: Value) -> bool {
        // La posizione zero non è usata.
        let at = self.program.globals.iter().position(|g| g == name);
        at.map(|i| self.globals[i + 1] = value).is_some()
    }

    /// Riga del sorgente a cui è arrivata un'esecuzione.
    pub fn line(&self, task: &Task<'p>) -> u32 {
        self.program.code.get(task.pc).map_or(0, |i| i.line)
    }

    pub fn tasks(&self) -> &[Task<'p>] {
        &self.tasks
    }

    /// Avvia uno script per nome; restituisce l'identificativo dell'esecuzione.
    pub fn start(&mut self, name: &str, arguments: &[Value]) -> Option<u32> {
        let position = self.program.scripts.iter().position(|s| s.name == name)?;
        let mut stack = Stack(arguments.to_vec());
        self.start_position(position as u32 + 1, &mut stack)
    }

    /// `RUN` indica gli script per posizione nel file, a partire da 1, e non per identificativo.
    fn start_position(&mut self, position: u32, caller: &mut Stack) -> Option<u32> {
        let script = self
            .program
            .scripts
            .get((position as usize).checked_sub(1)?)?;
        let mut stack = Stack::default();
        // Il passaggio inverte l'ordine: il primo argomento finisce in cima.
        (0..script.param_count).for_each(|_| stack.push(caller.pop()));
        let id = self.next_id;
        self.next_id += 1;
        self.tasks.push(Task {
            id,
            script,
            stack,
            pc: script.entry as usize,
            resume: 0,
            locals: vec![Value::ZERO; script.locals.len()],
            handlers: Vec::new(),
            handler: 0,
            handling: false,
            waiting: None,
            turns: 1,
            ended: false,
        });
        Some(id)
    }

    /// Un turno di gioco: prima i gestori di eccezione di tutti gli script, poi gli script stessi.
    pub fn turn(&mut self, host: &mut impl Host) -> Result<(), Fault> {
        for handlers in [true, false] {
            let mut i = 0;
            while i < self.tasks.len() {
                // Uno script avviato dall'ultimo della lista parte dal turno successivo.
                let last = i + 1 == self.tasks.len();
                let t = &mut self.tasks[i];
                if handlers && !t.handling && t.waiting.is_none() {
                    t.handler = 0;
                    if let Some(&address) = t.handlers.last() {
                        t.resume = std::mem::replace(&mut t.pc, address as usize);
                        t.handling = true;
                    }
                }
                if t.handling == handlers && !t.ended {
                    self.run(i, host)?;
                }
                if last {
                    break;
                }
                i += 1;
            }
        }
        // Come nell'originale, chi è già finito viene tolto scorrendo la lista in ordine.
        let mut i = 0;
        while i < self.tasks.len() {
            if self.tasks[i].ended {
                self.tasks.remove(i);
                continue;
            }
            self.tasks[i].turns = self.tasks[i].turns.wrapping_add(1);
            if let Some(child) = self.tasks[i].waiting {
                if !self.tasks.iter().any(|t| t.id == child) {
                    self.tasks[i].waiting = None;
                    self.tasks[i].pc += 1;
                }
            }
            i += 1;
        }
        Ok(())
    }

    fn run(&mut self, task: usize, host: &mut impl Host) -> Result<(), Fault> {
        let handling = self.tasks[task].handling;
        for _ in 0..STEP_LIMIT {
            if self.tasks[task].waiting.is_some() {
                return Ok(());
            }
            let flow = self.step(task, host)?;
            let t = &mut self.tasks[task];
            let yielded = match flow {
                Flow::Next if t.ended || t.waiting.is_some() => true,
                Flow::Next => {
                    t.pc += 1;
                    false
                }
                Flow::Goto(pc) => {
                    t.pc = pc;
                    false
                }
                Flow::Yield(pc) => {
                    t.pc = pc;
                    true
                }
            };
            if yielded || t.handling != handling {
                return Ok(());
            }
        }
        Err(Fault::Runaway {
            script: self.tasks[task].script.name.clone(),
        })
    }

    fn variable(&mut self, task: usize, index: i64) -> Result<&mut Value, Fault> {
        let t = &mut self.tasks[task];
        let fault = Fault::BadVariable { index, at: t.pc };
        let index = usize::try_from(index).map_err(|_| fault.clone())?;
        match index.checked_sub(t.script.var_offset as usize + 1) {
            // Alcuni script originali scrivono oltre la fine dei loro array.
            Some(local) if local < t.locals.len() + OVERRUN => {
                if local >= t.locals.len() {
                    t.locals.resize(local + 1, Value::ZERO);
                }
                t.locals.get_mut(local)
            }
            Some(_) => None,
            None => self.globals.get_mut(index),
        }
        .ok_or(fault)
    }

    fn step(&mut self, task: usize, host: &mut impl Host) -> Result<Flow, Fault> {
        let at = self.tasks[task].pc;
        let i = *self.program.code.get(at).ok_or(Fault::OutOfCode { at })?;
        let target = i.operand as usize;
        let unsupported = Err(Fault::Unsupported {
            opcode: i.opcode,
            at,
        });
        // I salti all'indietro (accesso 1) cedono il turno, quelli in avanti no.
        let jump = if i.access == 1 {
            Flow::Yield(target)
        } else {
            Flow::Goto(target)
        };
        let t = &mut self.tasks[task];
        let s = &mut t.stack;
        match (i.opcode, i.data_type) {
            (Opcode::Line, _) => {}
            (Opcode::End, _) => t.ended = true,
            (Opcode::Jump, _) => return Ok(jump),
            // Chiude i cicli con contatore. ScriptLibraryR.dll non la conosce: che non ceda il turno è un'ipotesi.
            (Opcode::Unknown47, _) => return Ok(Flow::Goto(target)),
            (Opcode::Wait, _) => {
                if s.pop().bits == 0 {
                    return Ok(jump);
                }
                t.turns = 1;
            }
            (Opcode::Sleep, _) => {
                let done = ((s.pop_f32() * TURNS_PER_SECOND) as i64 as u32) < t.turns;
                s.push(Value::bool(done));
            }
            (Opcode::Call, _) => host.call(i.operand, s),
            (Opcode::Run, _) => {
                let mut caller = std::mem::take(&mut t.stack);
                let child = self.start_position(i.operand, &mut caller);
                let t = &mut self.tasks[task];
                t.stack = caller;
                if i.access != 2 {
                    t.waiting = child;
                }
            }
            (Opcode::Except, _) => t.handlers.push(i.operand),
            (Opcode::EndExcept, _) if i.access == 1 => {
                t.handlers.pop();
            }
            (Opcode::EndExcept, _) => return Ok(Flow::Yield(at + 1)),
            (Opcode::RetExcept, _) => {
                t.handling = false;
                return Ok(Flow::Goto(std::mem::take(&mut t.resume)));
            }
            (Opcode::FailExcept, _) => {
                t.handler += 1;
                let outer = t
                    .handlers
                    .len()
                    .checked_sub(t.handler + 1)
                    .map(|n| t.handlers[n]);
                return Ok(Flow::Goto(match outer {
                    Some(address) => address as usize,
                    None => {
                        t.handling = false;
                        std::mem::take(&mut t.resume)
                    }
                }));
            }
            (Opcode::BrkExcept, _) => {
                let keep = t.handlers.len().saturating_sub(t.handler + 1);
                t.handlers.truncate(keep);
                t.handling = false;
                t.resume = 0;
            }
            (Opcode::Push, kind) if i.access == 1 => s.push(Value {
                bits: i.operand,
                kind,
            }),
            (Opcode::Push, _) => {
                let v = *self.variable(task, f32::from_bits(i.operand) as i64)?;
                self.tasks[task].stack.push(v);
            }
            (Opcode::Pop, _) => {
                let v = s.pop();
                if i.access != 1 {
                    *self.variable(task, i64::from(i.operand))? = v;
                }
            }
            // Legge un elemento di array: in cima c'è l'indice già sommato alla base.
            (Opcode::RefPush, _) if i.access == 2 => {
                let index = s.pop_f32() as i64;
                let v = *self.variable(task, index)?;
                self.tasks[task].stack.push(v);
            }
            (Opcode::RefAndOffsetPush, _) => {
                let (base, offset) = (s.pop_f32(), s.pop_f32());
                if i.access != 1 {
                    s.push(Value {
                        bits: base.to_bits(),
                        kind: 7,
                    });
                    s.push(Value::float(offset));
                }
                let v = *self.variable(task, (base + offset) as i64)?;
                self.tasks[task].stack.push(v);
            }
            (Opcode::RefAndOffsetPop, _) => {
                let (v, a, b) = (s.pop(), s.pop_f32(), s.pop_f32());
                if i.access != 1 {
                    *self.variable(task, (a + b) as i64)? = v;
                }
            }
            (Opcode::StackCopy, _) => {
                let v =
                    s.0.len()
                        .checked_sub(target + 1)
                        .map_or(Value::ZERO, |n| s.0[n]);
                s.push(v);
            }
            (Opcode::Swap, INT) => {
                let (a, b) = (s.pop(), s.pop());
                s.push(a);
                s.push(b);
            }
            (Opcode::IntCast, kind) if i.access == 1 => match kind {
                INT => {
                    let v = s.pop_f32();
                    s.push(Value::int(v as i64 as i32));
                }
                FLOAT => {
                    let v = s.pop().bits;
                    s.push(Value::float(v as f32));
                }
                VECTOR | 4 | BOOL => {
                    let bits = s.pop().bits;
                    s.push(Value { bits, kind });
                }
                _ => {}
            },
            (Opcode::Not, _) => {
                let v = s.pop().bits == 0;
                s.push(Value::bool(v));
            }
            (Opcode::And | Opcode::Or, _) => {
                let (b, a) = (s.pop().bits != 0, s.pop().bits != 0);
                s.push(Value::bool(if i.opcode == Opcode::And {
                    a && b
                } else {
                    a || b
                }));
            }
            (Opcode::Eq | Opcode::Neq, INT | BOOL) => {
                let equal = s.pop().bits == s.pop().bits;
                s.push(Value::bool(equal == (i.opcode == Opcode::Eq)));
            }
            (
                Opcode::Eq | Opcode::Neq | Opcode::Geq | Opcode::Leq | Opcode::Gt | Opcode::Lt,
                FLOAT,
            ) => {
                let (b, a) = (s.pop_f32(), s.pop_f32());
                s.push(Value::bool(match i.opcode {
                    Opcode::Eq => a == b,
                    Opcode::Neq => a != b,
                    Opcode::Geq => a >= b,
                    Opcode::Leq => a <= b,
                    Opcode::Gt => a > b,
                    _ => a < b,
                }));
            }
            (Opcode::UMinus, FLOAT) => {
                let v = -s.pop_f32();
                s.push(Value::float(v));
            }
            (Opcode::Add | Opcode::Minus, VECTOR) => {
                let (b, a) = (s.pop_vector(), s.pop_vector());
                let sign = if i.opcode == Opcode::Add { 1.0 } else { -1.0 };
                s.push_vector([0, 1, 2].map(|n| a[n] + sign * b[n]));
            }
            (Opcode::Times, VECTOR) => {
                let (v, k) = (s.pop_vector(), s.pop_f32());
                s.push_vector(v.map(|c| c * k));
            }
            // Dividendo per zero l'originale lascia sulla pila anche il dividendo.
            (Opcode::Divide | Opcode::Modulus, FLOAT) => {
                let b = s.pop_f32();
                let v = if b == 0.0 {
                    0.0
                } else if i.opcode == Opcode::Divide {
                    s.pop_f32() / b
                } else {
                    let (a, n) = (s.pop_f32(), b as i32);
                    if n == 0 {
                        0.0
                    } else {
                        a - (a as i32).wrapping_div(n).wrapping_mul(n) as f32
                    }
                };
                s.push(Value::float(v));
            }
            (Opcode::Add | Opcode::Minus | Opcode::Times, FLOAT) => {
                let (b, a) = (s.pop_f32(), s.pop_f32());
                s.push(Value::float(match i.opcode {
                    Opcode::Add => a + b,
                    Opcode::Minus => a - b,
                    _ => a * b,
                }));
            }
            _ => return unsupported,
        }
        Ok(Flow::Next)
    }
}
