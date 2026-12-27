//! A 68000 assembler, in the manner of Devpac and vasm: macros, sections,
//! conditions, local labels, and branches that find their own size. Anything
//! between Z80 and ENDZ80 is for the other processor.

use crate::expr::Scope;
use crate::isa::{self, Arg, CC};
use crate::z80asm;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Kind {
    #[default]
    Code,
    Data,
    Bss,
}
#[derive(Clone, Debug, Default)]
pub struct Section {
    pub name: String,
    pub kind: Kind,
    pub data: Vec<u8>,
    /// Beyond the data, for BSS.
    pub size: u32,
    /// Where it has to be, if it's been told.
    pub org: Option<u32>,
    /// Longs that need a section's address adding.
    pub relocs: Vec<(u32, usize)>,
}
#[derive(Clone, Debug)]
pub struct Line {
    pub section: usize,
    pub offset: u32,
    pub length: u32,
    pub file: usize,
    pub line: u32,
    pub source: String,
}
#[derive(Clone, Debug, Default)]
pub struct Program {
    pub sections: Vec<Section>,
    pub lines: Vec<Line>,
    /// Names, the section they're in (or none, for constants), and how far.
    pub labels: Vec<(String, Option<usize>, u32)>,
    pub files: Vec<String>,
    /// Lines of the Z80's, by where they'll be in its memory: address, length, file and line.
    pub sound: Vec<(u32, u32, usize, u32)>,
}
/// Where the 68000 sees the Z80's memory.
pub const SOUND: u32 = 0xA0_0000;
impl Program {
    /// Puts each section at an address: the bytes to go there.
    pub fn place(&self, bases: &[u32]) -> Vec<(u32, Vec<u8>)> {
        self.sections.iter().enumerate().map(|(i, s)| {
            let mut d = s.data.clone();
            for (at, to) in &s.relocs {
                let at = *at as usize;
                let v = u32::from_be_bytes(d[at..at + 4].try_into().unwrap()).wrapping_add(bases[*to]);
                d[at..at + 4].copy_from_slice(&v.to_be_bytes());
            }
            (bases[i], d)
        }).collect()
    }
    /// The cartridge it makes, and where each of its sections went. Code and data follow one another from
    /// the start; what's only space is in the 68000's memory. Without a header, it's given one.
    pub fn rom(&self) -> Res<(Vec<u32>, Vec<u8>)> {
        const RAM: u32 = 0xFF_0000;
        let whole = self.sections.iter().any(|s| s.org == Some(0) && !s.data.is_empty()) || self.sections[0].org.is_none() && self.sections[0].data.get(0x100..0x104) == Some(b"SEGA");
        let (mut rom, mut ram) = (if whole { 0 } else { 0x202 }, RAM);
        let bases: Vec<u32> = self.sections.iter().map(|s| {
            let size = (s.data.len() as u32).max(s.size) + 1 & !1;
            let next = if s.kind == Kind::Bss || s.org.is_some_and(|o| o & 0xFF_FFFF >= 0xE0_0000) { &mut ram } else { &mut rom };
            let at = s.org.unwrap_or(*next);
            *next = at + size;
            at
        }).collect();
        let mut out = vec![];
        for (at, d) in self.place(&bases) {
            let end = at as usize + d.len();
            if d.is_empty() || at & 0xFF_FFFF >= 0xE0_0000 && d.iter().all(|b| *b == 0) {
                continue;
            }
            if end > 4 << 20 {
                return Err(format!("There can’t be anything at ${at:X}: a cartridge goes up to $3FFFFF."));
            }
            if out.len() < end {
                out.resize(end, 0);
            }
            out[at as usize..end].copy_from_slice(&d);
        }
        if out.is_empty() {
            return Err("There’s nothing in it.".into());
        }
        if !whole {
            let first = bases.iter().zip(&self.sections).find(|(_, s)| !s.data.is_empty()).map_or(0x202, |x| *x.0);
            let start = self.labels.iter().find(|l| l.0.eq_ignore_ascii_case("start")).and_then(|l| Some(bases[l.1?].wrapping_add(l.2))).unwrap_or(first);
            let mut long = |i: usize, v: u32| out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
            (0..64).for_each(|i| long(i, 0x200));
            long(0, 0xFF_FE00);
            long(1, start);
            out[0x200..0x202].copy_from_slice(&[0x4E, 0x73]);
            out[0x100..0x200].fill(b' ');
            for (at, t) in [(0x100, "SEGA MEGA DRIVE"), (0x120, "UNTITLED"), (0x150, "UNTITLED"), (0x180, "GM 00000000-00"), (0x190, "J6"), (0x1F0, "JUE")] {
                out[at..at + t.len()].copy_from_slice(t.as_bytes());
            }
            out[0x1A0..0x1B0].copy_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0, 0, 0, 0xFF, 0xFF, 0xFF]);
        }
        if out.len() & 1 != 0 {
            out.push(0);
        }
        if out.get(0x100..0x104) == Some(b"SEGA") {
            let end = out.len() as u32 - 1;
            out[0x1A4..0x1A8].copy_from_slice(&end.to_be_bytes());
            let sum = out[0x200..].chunks(2).fold(0u16, |s, w| s.wrapping_add(u16::from_be_bytes([w[0], w[1]])));
            out[0x18E..0x190].copy_from_slice(&sum.to_be_bytes());
        }
        Ok((bases, out))
    }
    /// Bases for a program that says where everything goes.
    pub fn fixed(&self) -> Option<Vec<u32>> {
        self.sections.iter().map(|s| if s.size == 0 && s.data.is_empty() { Some(s.org.unwrap_or(0)) } else { s.org }).collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Val {
    v: i64,
    section: Option<usize>,
    unknown: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Base {
    A(u16),
    Pc,
}
#[derive(Clone, Debug)]
struct Indexed {
    base: Base,
    index: (u16, bool),
    offset: Option<String>,
}
#[derive(Clone, Debug)]
enum Operand {
    D(u16),
    A(u16),
    Ind(u16),
    Post(u16),
    Pre(u16),
    Disp(u16, String),
    PcDisp(String),
    Index(Indexed),
    AbsW(String),
    AbsL(String),
    Imm(String),
    /// Anything else: sr, or a list of registers.
    Word(String),
}

/// A line, and where it's from.
#[derive(Clone)]
struct Src {
    file: usize,
    line: u32,
    text: Rc<str>,
}

struct Macro {
    body: Vec<Src>,
}

struct Asm<'a> {
    scope: &'a dyn Scope,
    p: Program,
    current: usize,
    old: HashMap<String, Val>,
    new: HashMap<String, Val>,
    /// Which of those can't be changed.
    sets: HashSet<String>,
    order: Vec<String>,
    global: String,
    macros: HashMap<String, Rc<Macro>>,
    cache: HashMap<PathBuf, Vec<Src>>,
    expansions: u32,
    rs: i64,
    /// Branches that had to be longer, by their number in order.
    wide: HashSet<u32>,
    branches: u32,
    last: bool,
    /// Names for registers and for lists of them.
    aliases: HashMap<String, String>,
    code: Vec<u16>,
    code_relocs: Vec<(usize, usize)>,
    depth: u32,
    stop: bool,
    /// Leaving a macro early.
    leave: bool,
    /// Rows of dots waiting to be tiles, and how many it takes.
    rows: Vec<Vec<u8>>,
    tall: usize,
    grew: bool,
    /// The address of the statement being assembled.
    here: Val,
    lines_left: u32,
}

type Res<T> = Result<T, String>;

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '@' | '$')
}

/// Cuts at commas that aren't inside anything.
fn split(s: &str) -> Vec<String> {
    let mut out = vec![];
    let (mut depth, mut quote, mut from) = (0, None, 0);
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')' | ']' | '}') => depth -= 1,
            (None, ',') if depth == 0 => {
                out.push(s[from..i].trim().to_string());
                from = i + 1;
            }
            _ => {}
        }
    }
    let t = s[from..].trim();
    if !t.is_empty() || !out.is_empty() {
        out.push(t.to_string());
    }
    out
}

fn register(s: &str) -> Option<u16> {
    let b = s.as_bytes();
    if s.eq_ignore_ascii_case("sp") {
        return Some(15);
    }
    match b {
        [k, n @ b'0'..=b'7'] => match k.to_ascii_lowercase() {
            b'd' => Some((n - b'0') as u16),
            b'a' => Some(8 + (n - b'0') as u16),
            _ => None,
        },
        _ => None,
    }
}
/// An index register: `d0`, `a1.l`.
fn index(s: &str) -> Option<(u16, bool)> {
    let (r, long) = match s.rsplit_once('.') {
        Some((r, "l" | "L")) => (r, true),
        Some((r, "w" | "W")) => (r, false),
        Some(_) => return None,
        None => (s, false),
    };
    register(r.trim()).map(|r| (r, long))
}
/// `d0-d3/a2` as a mask with d0 at the bottom.
fn reg_list(s: &str) -> Option<u16> {
    let mut m = 0;
    for part in s.split('/') {
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (register(a.trim())?, register(b.trim())?),
            None => (register(part.trim())?, register(part.trim())?),
        };
        for r in a.min(b)..=a.max(b) {
            m |= 1 << r;
        }
    }
    Some(m)
}
fn closing(s: &str, open: usize) -> Option<usize> {
    let mut depth = 0;
    let mut quote = None;
    for (i, c) in s[open..].char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + i);
                }
            }
            _ => {}
        }
    }
    None
}

fn operand(s: &str) -> Res<Operand> {
    use Operand::*;
    let s = s.trim();
    if s.is_empty() {
        return Err("There’s an operand missing.".into());
    }
    if let Some(e) = s.strip_prefix('#') {
        return Ok(Imm(e.trim().into()));
    }
    if let Some(r) = register(s) {
        return Ok(if r < 8 { D(r) } else { A(r - 8) });
    }
    let low = s.to_ascii_lowercase();
    if let Some(r) = s.strip_prefix("-(").and_then(|r| r.strip_suffix(')')).and_then(|r| register(r.trim())).filter(|r| *r > 7) {
        return Ok(Pre(r - 8));
    }
    if let Some(r) = s.strip_prefix('(').and_then(|r| r.strip_suffix(")+")).and_then(|r| register(r.trim())).filter(|r| *r > 7) {
        return Ok(Post(r - 8));
    }
    // Something in brackets at the end, with a register in it?
    if s.ends_with(')') {
        let mut open = None;
        for (i, c) in s.char_indices() {
            if c == '(' && closing(s, i) == Some(s.len() - 1) {
                open = Some(i);
                break;
            }
        }
        if let Some(o) = open {
            let before = s[..o].trim();
            let parts = split(&s[o + 1..s.len() - 1]);
            let known = |p: &str| p.eq_ignore_ascii_case("pc") || index(p).is_some();
            // (`(d0)` can't be an address, so it isn't a register name here.)
            if parts.iter().any(|p| known(p)) && (before.is_empty() || !before.ends_with(|c: char| "+-*/&|!~<>=".contains(c))) {
                return bracketed(before, &parts);
            }
        }
    }
    if let Some(a) = low.strip_suffix(".w").filter(|a| !a.trim().is_empty()) {
        return Ok(AbsW(s[..a.len()].into()));
    }
    if let Some(a) = low.strip_suffix(".l").filter(|a| !a.trim().is_empty()) {
        return Ok(AbsL(s[..a.len()].into()));
    }
    if reg_list(s).is_some() || matches!(low.as_str(), "sr" | "ccr" | "usp") {
        return Ok(Word(low));
    }
    Ok(AbsL(s.into()))
}

fn bracketed(before: &str, parts: &[String]) -> Res<Operand> {
    use Operand::*;
    let mut offset = (!before.is_empty()).then(|| before.to_string());
    let (mut base, mut x) = (None, None);
    for p in parts {
        if p.eq_ignore_ascii_case("pc") {
            base = Some(Base::Pc);
        } else if let Some(r) = register(p).filter(|r| *r > 7 && base.is_none()) {
            base = Some(Base::A(r - 8));
        } else if let Some(i) = index(p) {
            if x.replace(i).is_some() {
                return Err("There are two index registers there.".into());
            }
        } else if offset.is_none() {
            offset = Some(p.into());
        } else {
            return Err(format!("“{p}” doesn’t belong in that address."));
        }
    }
    Ok(match (base, x, offset) {
        (Some(Base::A(r)), None, None) => Ind(r),
        (Some(Base::A(r)), None, Some(d)) => Disp(r, d),
        (Some(Base::Pc), None, d) => PcDisp(d.unwrap_or("*".into())),
        (Some(base), Some(index), offset) => Index(Indexed { base, index, offset }),
        _ => return Err("That address needs an address register, or PC.".into()),
    })
}

impl Asm<'_> {
    // MARK: Expressions

    fn eval(&self, s: &str) -> Res<Val> {
        let c: Vec<char> = s.chars().collect();
        let mut at = 0;
        let v = self.binary(&c, &mut at, 0)?;
        skip(&c, &mut at);
        if at < c.len() {
            return Err(format!("“{}” doesn’t make sense.", s.trim()));
        }
        Ok(v)
    }
    /// A plain number that has to be known now.
    fn number(&self, s: &str) -> Res<i64> {
        let v = self.eval(s)?;
        if v.unknown && self.last {
            return Err(format!("“{s}” isn’t known here."));
        }
        if v.section.is_some() && self.last {
            return Err(format!("“{s}” is an address, not a number."));
        }
        Ok(v.v)
    }

    fn binary(&self, c: &[char], at: &mut usize, min: u8) -> Res<Val> {
        let mut a = self.unary(c, at)?;
        loop {
            skip(c, at);
            let two: String = c[*at..(*at + 2).min(c.len())].iter().collect();
            let (op, p): (&str, u8) = match two.as_str() {
                "||" => ("||", 1),
                "&&" => ("&&", 2),
                "==" => ("=", 5),
                "<>" | "!=" => ("!=", 5),
                "<=" => ("<=", 6),
                ">=" => (">=", 6),
                "<<" => ("<<", 9),
                ">>" => (">>", 9),
                "//" => ("%", 8),
                _ => match c.get(*at) {
                    Some('=') => ("=", 5),
                    Some('<') => ("<", 6),
                    Some('>') => (">", 6),
                    Some('+') => ("+", 7),
                    Some('-') => ("-", 7),
                    Some('*') => ("*", 8),
                    Some('/') => ("/", 8),
                    Some('%') => ("%", 8),
                    Some('&') => ("&", 10),
                    Some('|' | '!') => ("|", 10),
                    Some('^') => ("^", 10),
                    _ => return Ok(a),
                },
            };
            if p <= min {
                return Ok(a);
            }
            *at += if two.starts_with(op) || op.len() == 2 || matches!(two.as_str(), "==" | "//") { if op.len() == 2 || matches!(two.as_str(), "==" | "//") { 2 } else { 1 } } else { 1 };
            let b = self.binary(c, at, p)?;
            let truth = |b: bool| if b { -1 } else { 0 };
            let unknown = a.unknown || b.unknown;
            let section = match op {
                "+" if a.section.is_none() || b.section.is_none() => a.section.or(b.section),
                "-" if b.section.is_none() => a.section,
                "-" if a.section == b.section => None,
                "=" | "!=" | "<" | ">" | "<=" | ">=" if a.section == b.section => None,
                _ if a.section.is_some() || b.section.is_some() => {
                    if unknown || !self.last { None } else { return Err("Addresses can only be added to, and taken from one another.".into()) }
                }
                _ => None,
            };
            let (x, y) = (a.v, b.v);
            let v = match op {
                "||" => truth(x != 0 || y != 0),
                "&&" => truth(x != 0 && y != 0),
                "=" => truth(x == y),
                "!=" => truth(x != y),
                "<=" => truth(x <= y),
                ">=" => truth(x >= y),
                "<" => truth(x < y),
                ">" => truth(x > y),
                "<<" => x.wrapping_shl(y as u32 & 63),
                ">>" => ((x as u32) >> (y as u32 & 31)) as i64,
                "+" => x.wrapping_add(y),
                "-" => x.wrapping_sub(y),
                "*" => x.wrapping_mul(y),
                "/" | "%" if y == 0 => {
                    if unknown { 0 } else { return Err("That divides by zero.".into()) }
                }
                "/" => x / y,
                "%" => x % y,
                "&" => x & y,
                "|" => x | y,
                _ => x ^ y,
            };
            a = Val { v, section, unknown };
        }
    }

    fn unary(&self, c: &[char], at: &mut usize) -> Res<Val> {
        skip(c, at);
        let Some(&k) = c.get(*at) else { return Err("There’s something missing.".into()) };
        let plain = |v: i64| Ok(Val { v, ..Default::default() });
        let digits = |at: &mut usize, radix: u32| -> Res<Val> {
            let from = *at;
            let mut v: i64 = 0;
            while let Some(d) = c.get(*at).and_then(|c| if *c == '_' { Some(99) } else { c.to_digit(radix) }) {
                if d != 99 {
                    v = v.wrapping_mul(radix as i64).wrapping_add(d as i64);
                }
                *at += 1;
            }
            if *at == from { Err("There’s a number missing.".into()) } else { Ok(Val { v, ..Default::default() }) }
        };
        match k {
            '-' | '~' | '+' => {
                *at += 1;
                let v = self.unary(c, at)?;
                plain(match k {
                    '-' => -v.v,
                    '~' => !v.v,
                    _ => v.v,
                }).map(|r| Val { unknown: v.unknown, section: if k == '+' { v.section } else { None }, ..r })
            }
            '(' => {
                *at += 1;
                let v = self.binary(c, at, 0)?;
                skip(c, at);
                if c.get(*at) != Some(&')') {
                    return Err("There’s a “)” missing.".into());
                }
                *at += 1;
                Ok(v)
            }
            '$' if c.get(*at + 1).is_some_and(|c| c.is_ascii_hexdigit()) => {
                *at += 1;
                digits(at, 16)
            }
            '%' => {
                *at += 1;
                digits(at, 2)
            }
            '*' => {
                *at += 1;
                Ok(self.here)
            }
            '\'' | '"' => {
                *at += 1;
                let mut v = 0;
                while let Some(&x) = c.get(*at) {
                    *at += 1;
                    if x == k {
                        return plain(v);
                    }
                    v = v << 8 | x as i64 & 0xFF;
                }
                Err("There’s a quote missing.".into())
            }
            '0' if matches!(c.get(*at + 1), Some('x' | 'X')) => {
                *at += 2;
                digits(at, 16)
            }
            _ if k.is_ascii_digit() => {
                // (`1$` is a local label.)
                let end = (*at..c.len()).find(|i| !c[*i].is_ascii_digit()).unwrap_or(c.len());
                if c.get(end) == Some(&'$') {
                    let n: String = c[*at..=end].iter().collect();
                    *at = end + 1;
                    return self.label(&n);
                }
                digits(at, 10)
            }
            _ if is_name(k) => {
                let from = *at;
                while c.get(*at).is_some_and(|c| is_name(*c)) {
                    *at += 1;
                }
                let n: String = c[from..*at].iter().collect();
                self.label(&n)
            }
            _ => Err(format!("Didn’t expect “{k}”.")),
        }
    }

    fn full(&self, n: &str) -> String {
        if n.starts_with('.') || n.ends_with('$') { format!("{}{n}", self.global) } else { n.into() }
    }
    fn label(&self, n: &str) -> Res<Val> {
        let f = self.full(n);
        if let Some(v) = self.new.get(&f).or_else(|| self.old.get(&f)) {
            return Ok(*v);
        }
        if n.eq_ignore_ascii_case("__rs") {
            return Ok(Val { v: self.rs, ..Default::default() });
        }
        if let Some(v) = self.scope.name(n) {
            return Ok(Val { v, ..Default::default() });
        }
        if self.last {
            return Err(format!("There’s nothing called “{n}”."));
        }
        Ok(Val { unknown: true, ..Default::default() })
    }
    fn define(&mut self, name: &str, v: Val, set: bool) -> Res<()> {
        let f = self.full(name);
        if let Some(was) = self.new.get(&f) {
            if !(set && self.sets.contains(&f)) && *was != v {
                return Err(format!("“{name}” is already something else."));
            }
        } else {
            self.order.push(f.clone());
        }
        if set {
            self.sets.insert(f.clone());
        }
        self.new.insert(f, v);
        Ok(())
    }

    // MARK: Putting out code

    fn section(&mut self) -> &mut Section {
        &mut self.p.sections[self.current]
    }
    fn offset(&self) -> u32 {
        let s = &self.p.sections[self.current];
        if s.kind == Kind::Bss { s.size } else { s.data.len() as u32 }
    }
    fn position(&self) -> Val {
        match self.p.sections[self.current].org {
            // It's already known where this will be.
            Some(at) => Val { v: at as i64 + self.offset() as i64, ..Default::default() },
            None => Val { v: self.offset() as i64, section: Some(self.current), unknown: false },
        }
    }
    fn space(&mut self, n: u32, fill: u8) -> Res<()> {
        if n > 64 << 20 || self.offset() + n > 64 << 20 {
            return Err("That’s far too big.".into());
        }
        let s = self.section();
        if s.kind == Kind::Bss { s.size += n } else { s.data.resize(s.data.len() + n as usize, fill) }
        Ok(())
    }
    fn bytes(&mut self, b: &[u8]) -> Res<()> {
        let s = self.section();
        if s.kind == Kind::Bss {
            if b.iter().any(|b| *b != 0) {
                return Err("There can’t be anything in a BSS section but space.".into());
            }
            s.size += b.len() as u32;
        } else {
            s.data.extend(b);
        }
        Ok(())
    }
    fn value(&mut self, e: &str, size: u8) -> Res<()> {
        let v = self.eval(e)?;
        if size == b'l' {
            if let (Some(to), false) = (v.section, self.p.sections[self.current].kind == Kind::Bss) {
                let at = self.offset();
                self.section().relocs.push((at, to));
            }
            return self.bytes(&(v.v as u32).to_be_bytes());
        }
        if v.section.is_some() && self.last {
            return Err(format!("“{e}” is an address, which needs a long."));
        }
        let range = if size == b'w' { -0x8000..=0xFFFF } else { -0x80..=0xFF };
        if self.last && !range.contains(&v.v) && !(0xFFFF_0000..=0xFFFF_FFFF).contains(&v.v) {
            return Err(format!("{} is too big.", v.v));
        }
        if size == b'w' { self.bytes(&(v.v as u16).to_be_bytes()) } else { self.bytes(&[v.v as u8]) }
    }

    fn word(&mut self, w: u16) {
        self.code.push(w);
    }
    fn long(&mut self, v: Val) {
        if let Some(s) = v.section {
            self.code_relocs.push((self.code.len(), s));
        }
        self.word((v.v >> 16) as u16);
        self.word(v.v as u16);
    }
    fn sixteen(&mut self, e: &str) -> Res<()> {
        let v = self.eval(e)?;
        if self.last {
            if v.section.is_some() {
                return Err(format!("“{e}” is an address, which doesn’t fit in a word."));
            }
            if !(-0x8000..=0xFFFF).contains(&v.v) && !(0xFFFF_8000..=0xFFFF_FFFF).contains(&v.v) {
                return Err(format!("{} doesn’t fit in a word.", v.v));
            }
        }
        self.word(v.v as u16);
        Ok(())
    }
    /// How far something is from the word about to be put out.
    fn relative(&self, e: &str) -> Res<(i64, bool)> {
        let v = self.eval(e)?;
        let from = self.here.v + self.code.len() as i64 * 2;
        // (With no section it's an address, which is fine if this has one as well.)
        let to = if v.section == self.here.section {
            v.v
        } else if v.unknown || !self.last {
            return Ok((v.v - from, v.section == self.here.section));
        } else {
            return Err(format!("“{e}” is in another section: it can’t be reached from here with an offset."));
        };
        Ok((to - from, true))
    }

    fn immediate(&mut self, e: &str, size: u8) -> Res<()> {
        match size {
            b'l' => {
                let v = self.eval(e)?;
                self.long(v);
            }
            b'b' => {
                let v = self.number(e)?;
                if self.last && !(-0x80..=0xFF).contains(&v) {
                    return Err(format!("{v} doesn’t fit in a byte."));
                }
                self.word(v as u16 & 0xFF);
            }
            _ => self.sixteen(e)?,
        }
        Ok(())
    }

    /// Puts out an address's extra words, and says what goes in the instruction's six bits.
    fn ea(&mut self, o: &Operand, size: u8) -> Res<u16> {
        use Operand::*;
        Ok(match o {
            D(r) => *r,
            A(r) => 8 | r,
            Ind(r) => 0x10 | r,
            Post(r) => 0x18 | r,
            Pre(r) => 0x20 | r,
            Disp(r, d) => {
                let v = self.eval(d)?;
                if self.last && (v.section.is_some() || !(-0x8000..=0x7FFF).contains(&v.v) && !(0xFFFF_8000..=0xFFFF_FFFF).contains(&v.v)) {
                    return Err(format!("{d} is too far for an offset."));
                }
                self.word(v.v as u16);
                0x28 | r
            }
            AbsW(e) => {
                self.sixteen(e)?;
                0x38
            }
            AbsL(e) => {
                let v = self.eval(e)?;
                self.long(v);
                0x39
            }
            PcDisp(e) => {
                let (d, _) = self.relative(e)?;
                if self.last && !(-0x8000..=0x7FFF).contains(&d) {
                    return Err("That’s too far away to be reached from the program counter.".into());
                }
                self.word(d as u16);
                0x3A
            }
            Imm(e) => {
                self.immediate(e, size)?;
                0x3C
            }
            Index(x) => {
                let (r, long) = x.index;
                let d = match &x.offset {
                    None => Val::default(),
                    Some(d) if x.base == Base::Pc => Val { v: self.relative(d)?.0, ..Default::default() },
                    Some(d) => self.eval(d)?,
                };
                if self.last && (d.section.is_some() || !(-128..=127).contains(&d.v) && !(0xFFFF_FF80..=0xFFFF_FFFF).contains(&d.v)) {
                    return Err("With an index, the offset has to be from -128 to 127.".into());
                }
                self.word(r << 12 | (long as u16) << 11 | d.v as u16 & 0xFF);
                match x.base {
                    Base::A(r) => 0x30 | r,
                    Base::Pc => 0x3B,
                }
            }
            Word(_) => return Err("That isn’t something that can go there.".into()),
        })
    }

    // MARK: Instructions

    fn instruction(&mut self, name: &str, size: Option<u8>, text: &str) -> Res<()> {
        let mut parts = split(&self.unalias(text));
        self.code.clear();
        self.code_relocs.clear();
        let same = |n: &str, from: &str, to: &str| n.strip_suffix(from).filter(|p| matches!(*p, "b" | "s" | "db")).map(|p| format!("{p}{to}"));
        let name = same(name, "lo", "cs").or(same(name, "hs", "cc")).or(if name == "dbra" { Some("dbf".into()) } else { None }).unwrap_or(name.into());
        let name = name.as_str();
        if parts.len() == 1 && matches!(name, "asl" | "asr" | "lsl" | "lsr" | "rol" | "ror" | "roxl" | "roxr") && register(&parts[0]).is_some() {
            parts.insert(0, "#1".into());
        }
        let ops: Vec<Operand> = parts.iter().map(|p| operand(p)).collect::<Res<_>>()?;
        let table = isa::table();
        let to_a = matches!(ops.last(), Some(Operand::A(_)));
        let from_imm = matches!(ops.first(), Some(Operand::Imm(_)));
        let mut names: Vec<String> = vec![];
        if to_a && matches!(name, "move" | "add" | "sub" | "cmp") {
            names.push(format!("{name}a"));
        }
        if from_imm && matches!(name, "add" | "sub" | "cmp" | "and" | "or" | "eor") {
            names.push(format!("{name}i"));
        }
        names.push(name.into());
        if name == "cmp" {
            names.push("cmpm".into());
        }
        if !table.iter().any(|o| o.name == name) {
            return Err(format!("“{name}” isn’t an instruction."));
        }
        let mut swapped = false;
        loop {
            let ops = if swapped { vec![ops[1].clone(), ops[0].clone()] } else { ops.clone() };
            for n in &names {
                let mut best: Option<&isa::Op> = None;
                for o in table.iter().filter(|o| o.name == *n) {
                    let fits = o.args.len() == ops.len() && o.args.iter().zip(&ops).all(|(a, p)| self.suits(a, p, o.size));
                    let sized = match size {
                        None => true,
                        Some(s) => o.size == s || o.size == b' ' || o.args.contains(&Arg::Branch) || matches!(o.name.as_str(), "swap" | "dbf"),
                    };
                    if fits && sized && (best.is_none() || size.is_none() && best.unwrap().size != b'w' && o.size == b'w') {
                        best = Some(o);
                    }
                }
                if let Some(o) = best {
                    let o = o.clone();
                    self.encode(&o, &ops, size)?;
                    return self.finish();
                }
            }
            if name == "exg" && !swapped && ops.len() == 2 {
                swapped = true;
            } else {
                break;
            }
        }
        Err(match size {
            Some(s) => format!("“{name}.{}” doesn’t come with those operands.", s as char),
            None => format!("“{name}” doesn’t come with those operands."),
        })
    }

    fn suits(&self, a: &Arg, o: &Operand, size: u8) -> bool {
        use Operand::*;
        let mode = match o {
            D(_) => 0,
            A(_) => 1,
            Ind(_) => 2,
            Post(_) => 3,
            Pre(_) => 4,
            Disp(..) => 5,
            Index(x) if x.base == Base::Pc => 10,
            Index(_) => 6,
            AbsW(_) => 7,
            AbsL(_) => 8,
            PcDisp(_) => 9,
            Imm(_) => 11,
            _ => 99,
        };
        let word = |s: &str| matches!(o, Word(w) if w == s);
        match a {
            Arg::Ea(m) => mode < 12 && m >> mode & 1 != 0 && !(mode == 1 && size == b'b'),
            Arg::To => mode < 12 && isa::DALT >> mode & 1 != 0,
            Arg::D0 | Arg::D9 => mode == 0,
            Arg::A0 | Arg::A9 => mode == 1,
            Arg::Post0 | Arg::Post9 => mode == 3,
            Arg::Pre0 | Arg::Pre9 => mode == 4,
            Arg::Off0 => mode == 5 || mode == 2,
            Arg::Imm | Arg::ImmB | Arg::ImmW | Arg::Quick | Arg::Quick8 | Arg::Vector4 => mode == 11,
            Arg::Branch | Arg::Branch16 => matches!(mode, 7 | 8),
            Arg::Sr => word("sr"),
            Arg::Ccr => word("ccr"),
            Arg::Usp => word("usp"),
            Arg::XList => mode < 2 || mode == 11 || matches!(o, Word(w) if reg_list(w).is_some()),
        }
    }

    fn encode(&mut self, o: &isa::Op, ops: &[Operand], size: Option<u8>) -> Res<()> {
        use Operand::*;
        let mut w = o.word;
        let mut x = o.ext.unwrap_or(0);
        self.word(0);
        if o.ext.is_some() {
            self.word(0);
        }
        let mut ops = ops.iter();
        for a in &o.args {
            let p = ops.next().unwrap();
            let r = match p {
                D(r) | A(r) | Ind(r) | Post(r) | Pre(r) | Disp(r, _) => *r,
                _ => 0,
            };
            match a {
                Arg::Ea(_) => w |= self.ea(p, o.size)?,
                Arg::To => {
                    let e = self.ea(p, o.size)?;
                    w |= (e & 7) << 9 | (e & 0x38) << 3;
                }
                Arg::D0 | Arg::A0 | Arg::Post0 | Arg::Pre0 => w |= r,
                Arg::D9 | Arg::A9 | Arg::Post9 | Arg::Pre9 => w |= r << 9,
                Arg::Off0 => {
                    match p {
                        Disp(_, d) => self.sixteen(d)?,
                        _ => self.word(0),
                    }
                    w |= r;
                }
                Arg::Imm | Arg::ImmB | Arg::ImmW => {
                    let Imm(e) = p else { unreachable!() };
                    self.immediate(e, match a {
                        Arg::Imm => o.size,
                        Arg::ImmB => b'b',
                        _ => b'w',
                    })?;
                }
                Arg::Quick | Arg::Quick8 | Arg::Vector4 => {
                    let Imm(e) = p else { unreachable!() };
                    let v = self.number(e)?;
                    let (ok, bits) = match a {
                        Arg::Quick => ((1..=8).contains(&v), (v as u16 & 7) << 9),
                        Arg::Quick8 => ((-128..=127).contains(&v) || (0xFFFF_FF80..=0xFFFF_FFFF).contains(&v), v as u16 & 0xFF),
                        _ => ((0..=15).contains(&v), v as u16 & 15),
                    };
                    if self.last && !ok {
                        return Err(format!("{v} is out of range for “{}”.", o.name));
                    }
                    w |= bits;
                }
                Arg::Branch => {
                    let (AbsL(e) | AbsW(e)) = p else { unreachable!() };
                    let n = self.branches;
                    self.branches += 1;
                    let (d, near) = self.relative(e)?;
                    let z = match size {
                        Some(b'b' | b's') => b's',
                        Some(_) => b'w',
                        None if self.wide.contains(&n) => b'w',
                        None => {
                            // (A short branch to the next instruction can't be: it'd mean a word one.)
                            if near && (!(-128..=127).contains(&d) || d == 0) || !near {
                                if self.wide.insert(n) {
                                    self.grew = true;
                                }
                                b'w'
                            } else {
                                b's'
                            }
                        }
                    };
                    match z {
                        b's' => {
                            if self.last && (d == 0 || !(-128..=127).contains(&d)) {
                                return Err("That’s too far for a short branch, or no distance at all.".into());
                            }
                            w |= d as u16 & 0xFF;
                        }
                        _ => {
                            if self.last && !(-0x8000..=0x7FFF).contains(&d) {
                                return Err("That’s too far for a branch.".into());
                            }
                            self.word(d as u16);
                        }
                    }
                }
                Arg::Branch16 => {
                    let (AbsL(e) | AbsW(e)) = p else { unreachable!() };
                    let (d, _) = self.relative(e)?;
                    if self.last && !(-0x8000..=0x7FFF).contains(&d) {
                        return Err("That’s too far for a branch.".into());
                    }
                    self.word(d as u16);
                }
                Arg::Sr | Arg::Ccr | Arg::Usp => {}
                Arg::XList => {
                    let m = match p {
                        D(r) => 1 << r,
                        A(r) => 0x100 << r,
                        Imm(e) => self.number(e)? as u16,
                        Word(s) => reg_list(s).unwrap(),
                        _ => unreachable!(),
                    };
                    // (Backwards, when it's being pushed.)
                    x |= m;
                }
            }
        }
        if o.args.contains(&Arg::XList) && w >> 3 & 7 == 4 {
            x = x.reverse_bits();
        }
        self.code[0] = w;
        if o.ext.is_some() {
            self.code[1] = x;
        }
        Ok(())
    }

    fn finish(&mut self) -> Res<()> {
        let at = self.offset();
        if at & 1 != 0 {
            return Err("Instructions have to be at even addresses: put EVEN before it.".into());
        }
        if self.p.sections[self.current].kind == Kind::Bss {
            return Err("There can’t be code in a BSS section.".into());
        }
        let b: Vec<u8> = self.code.iter().flat_map(|w| w.to_be_bytes()).collect();
        let r: Vec<_> = self.code_relocs.drain(..).map(|(i, s)| (at + i as u32 * 2, s)).collect();
        self.section().relocs.extend(r);
        self.bytes(&b)
    }

    // MARK: Lines

    fn load(&mut self, path: &Path) -> Res<Vec<Src>> {
        if let Some(s) = self.cache.get(path) {
            return Ok(s.clone());
        }
        let b = std::fs::read(path).map_err(|e| format!("“{}” can’t be read: {e}.", path.display()))?;
        let text: String = match String::from_utf8(b) {
            Ok(s) => s,
            Err(e) => e.into_bytes().iter().map(|b| *b as char).collect(),
        };
        let l = self.lines_of(&text, &path.to_string_lossy());
        self.cache.insert(path.into(), l.clone());
        Ok(l)
    }
    fn lines_of(&mut self, text: &str, name: &str) -> Vec<Src> {
        let file = self.p.files.iter().position(|f| f == name).unwrap_or_else(|| {
            self.p.files.push(name.into());
            self.p.files.len() - 1
        });
        text.lines().enumerate().map(|(i, l)| Src { file, line: i as u32 + 1, text: l.trim_end().into() }).collect()
    }
    fn beside(&self, s: &Src, name: &str) -> PathBuf {
        let p = Path::new(name);
        if p.is_absolute() {
            return p.into();
        }
        let dir = Path::new(&self.p.files[s.file]).parent().unwrap_or(Path::new("")).to_path_buf();
        let direct = dir.join(p);
        if direct.exists() {
            return direct;
        }
        // (Many of these were written where names' case didn't matter.)
        let mut at = dir;
        for part in p.components() {
            let want = part.as_os_str().to_string_lossy().to_lowercase();
            let found = std::fs::read_dir(if at.as_os_str().is_empty() { Path::new(".") } else { &at }).ok().and_then(|mut d| d.find_map(|e| e.ok().filter(|e| e.file_name().to_string_lossy().to_lowercase() == want)));
            at = match found {
                Some(e) => e.path(),
                None => at.join(part),
            };
        }
        at
    }

    fn run(&mut self, l: &[Src], at_line: Option<(usize, u32)>) -> Res<()> {
        self.depth += 1;
        if self.depth > 100 {
            return Err("Macros or includes are nested too deeply.".into());
        }
        // (Whether each condition we're in was true, and whether any part of it's been.)
        let mut conditions: Vec<(bool, bool)> = vec![];
        let mut i = 0;
        while i < l.len() && !self.stop && !self.leave {
            let s = &l[i];
            i += 1;
            let place = at_line.unwrap_or((s.file, s.line));
            let r = self.line(s, l, &mut i, &mut conditions, place);
            if let Err(e) = r {
                if e.starts_with('\u{1}') {
                    return Err(e);
                }
                let f = &self.p.files[place.0];
                let f = f.rsplit('/').next().unwrap();
                return Err(format!("\u{1}{f}{}line {}: {e}", if f.is_empty() { "" } else { ", " }, place.1));
            }
            self.lines_left = self.lines_left.checked_sub(1).ok_or("That goes on for ever.")?;
        }
        self.depth -= 1;
        Ok(())
    }

    fn line(&mut self, s: &Src, all: &[Src], next: &mut usize, conditions: &mut Vec<(bool, bool)>, place: (usize, u32)) -> Res<()> {
        let t = strip(&s.text);
        if t.trim().is_empty() {
            return Ok(());
        }
        let (label, op, args) = fields(t);
        let op = op.to_ascii_lowercase();
        let live = conditions.iter().all(|c| c.0);
        // Conditions first: they count even where nothing else does.
        match op.as_str() {
            "if" | "ifne" | "ifeq" | "ifgt" | "ifge" | "iflt" | "ifle" | "ifd" | "ifnd" | "ifc" | "ifnc" | "ifb" | "ifnb" => {
                let yes = live && match op.as_str() {
                    "ifd" => self.new.contains_key(&self.full(args)) || self.macros.contains_key(&args.to_ascii_lowercase()),
                    "ifnd" => !(self.new.contains_key(&self.full(args)) || self.macros.contains_key(&args.to_ascii_lowercase())),
                    "ifb" => args.trim().is_empty(),
                    "ifnb" => !args.trim().is_empty(),
                    "ifc" | "ifnc" => {
                        let p = split(args);
                        let same = p.len() == 2 && unquote(&p[0]) == unquote(&p[1]);
                        same == (op == "ifc")
                    }
                    _ => {
                        let v = self.number(args)?;
                        match op.as_str() {
                            "ifeq" => v == 0,
                            "ifgt" => v > 0,
                            "ifge" => v >= 0,
                            "iflt" => v < 0,
                            "ifle" => v <= 0,
                            _ => v != 0,
                        }
                    }
                };
                conditions.push((yes, yes));
                return Ok(());
            }
            "else" | "elseif" => {
                let c = conditions.last_mut().ok_or("There’s no IF for that ELSE.")?;
                *c = (!c.1, true);
                return Ok(());
            }
            "endc" | "endif" => {
                conditions.pop().ok_or("There’s no IF for that ENDC.")?;
                return Ok(());
            }
            _ => {}
        }
        if op == "z80" {
            let from = *next;
            while all.get(*next).is_some_and(|x| !fields(strip(&x.text)).1.eq_ignore_ascii_case("endz80")) {
                *next += 1;
            }
            if *next >= all.len() {
                return Err("There’s no ENDZ80 for it.".into());
            }
            *next += 1;
            return if live { self.sound(&all[from..*next - 1], args, label) } else { Ok(()) };
        }
        // Macros and repeats take what follows them.
        if op == "macro" || op == "rept" {
            let end = if op == "macro" { "endm" } else { "endr" };
            let from = *next;
            let mut deep = 0;
            loop {
                let Some(x) = all.get(*next) else { return Err(format!("There’s no {} for it.", end.to_uppercase())) };
                *next += 1;
                let o = fields(strip(&x.text)).1.to_ascii_lowercase();
                if o == op {
                    deep += 1;
                } else if o == end {
                    if deep == 0 {
                        break;
                    }
                    deep -= 1;
                }
            }
            if !live {
                return Ok(());
            }
            let body = all[from..*next - 1].to_vec();
            if op == "macro" {
                let n = if label.is_empty() { args.split(',').next().unwrap_or("").trim() } else { label };
                if n.is_empty() {
                    return Err("The macro needs a name.".into());
                }
                self.macros.insert(n.to_ascii_lowercase(), Rc::new(Macro { body }));
            } else {
                if !label.is_empty() {
                    self.place_label(label)?;
                }
                let n = self.number(args)?;
                for _ in 0..n.max(0) {
                    self.run(&body, (self.depth > 1).then_some(place))?;
                }
            }
            return Ok(());
        }
        if !live {
            return Ok(());
        }
        self.here = self.position();

        // Things that give a name a value.
        let set = matches!(op.as_str(), "set");
        if op == "equ" || op == "=" || set || op == "==" {
            let v = self.eval(args)?;
            return self.define(label, v, set);
        }
        if op == "equr" || op == "reg" {
            let to = self.unalias(args);
            self.aliases.insert(label.to_ascii_lowercase(), to);
            return Ok(());
        }
        let (name, size) = match op.rsplit_once('.') {
            Some((n, z)) if z.len() == 1 && !n.is_empty() => (n, Some(z.as_bytes()[0])),
            _ => (op.as_str(), None),
        };
        let unit = |s: Option<u8>| match s {
            Some(b'b') => 1,
            Some(b'l') => 4,
            _ => 2,
        };
        match name {
            "rs" | "so" => {
                if !label.is_empty() {
                    let v = Val { v: self.rs, ..Default::default() };
                    self.define(label, v, false)?;
                }
                self.rs += self.number(if args.is_empty() { "0" } else { args })? * unit(size);
                return Ok(());
            }
            "rsreset" | "clrso" => {
                self.rs = 0;
                return Ok(());
            }
            "rsset" | "setso" => {
                self.rs = self.number(args)?;
                return Ok(());
            }
            "offset" => return Err("OFFSET isn’t supported: use RSRESET and RS.".into()),
            _ => {}
        }
        // Words line themselves up: and labels on them with them.
        if self.macros.contains_key(name) {
            if !label.is_empty() {
                self.place_label(label)?;
            }
            return self.expand(name, size, args, place);
        }
        if matches!(name, "section" | "code" | "data" | "bss" | "code_c" | "data_c" | "bss_c" | "org") {
            self.change_section(name, args)?;
            if !label.is_empty() {
                self.place_label(label)?;
            }
            return Ok(());
        }
        if !label.is_empty() {
            self.place_label(label)?;
        }
        let from = self.offset();
        let section = self.current;
        match name {
            "" => return Ok(()),
            "xdef" | "xref" | "public" | "global" | "opt" | "ttl" | "title" | "list" | "nolist" | "page" | "plen" | "llen" | "spc" | "machine" | "cpu" | "mc68000" | "output" | "idnt" | "comment" | "debug" | "auto" | "near" | "far" | "noref" | "printt" | "echo" | "super" | "user" | "incdir" | "endasm" | "nopage" => return Ok(()),
            "end" => {
                self.stop = true;
                return Ok(());
            }
            "fail" => return Err(if args.is_empty() { "FAIL.".into() } else { args.into() }),
            "mexit" => {
                self.leave = true;
                return Ok(());
            }
            "include" => {
                let p = self.beside(s, &unquote(args));
                let l = self.load(&p)?;
                return self.run(&l, None);
            }
            "incbin" => {
                let p = split(args);
                let f = self.beside(s, &unquote(p.first().ok_or("Which file?")?));
                let b = std::fs::read(&f).map_err(|e| format!("“{}” can’t be read: {e}.", f.display()))?;
                let skip = match p.get(1) { Some(e) => self.number(e)?.max(0) as usize, None => 0 }.min(b.len());
                let n = match p.get(2) { Some(e) => self.number(e)?.max(0) as usize, None => b.len() }.min(b.len() - skip);
                self.bytes(&b[skip..skip + n])?;
            }
            "even" => {
                if from & 1 != 0 {
                    self.space(1, 0)?;
                }
            }
            "odd" => {
                if from & 1 == 0 {
                    self.space(1, 0)?;
                }
            }
            "cnop" | "align" => {
                let p = split(args);
                let (off, to) = match (name, &p[..]) {
                    ("cnop", [a, b]) => (self.number(a)?, self.number(b)?),
                    ("align", [a, ..]) => (0, self.number(a)?),
                    _ => return Err("It needs numbers.".into()),
                };
                if to > 0 {
                    let n = (off - from as i64).rem_euclid(to);
                    self.space(n as u32, 0)?;
                }
            }
            "ds" => {
                let p = split(args);
                let n = self.number(p.first().ok_or("How many?")?)?;
                if n < 0 {
                    return Err("There can’t be less than none.".into());
                }
                self.line_up(size)?;
                self.space((n * unit(size)).min(u32::MAX as i64) as u32, 0)?;
            }
            "dcb" | "blk" => {
                let p = split(args);
                let n = self.number(p.first().ok_or("How many?")?)?;
                self.line_up(size)?;
                for _ in 0..n.clamp(0, 1 << 22) {
                    self.value(p.get(1).map_or("0", |s| s), size.unwrap_or(b'w'))?;
                }
            }
            // Colours, as $RRGGBB: each a word, as near as the machine has.
            "rgb" => {
                for e in split(args) {
                    let v = self.number(&e)?;
                    let part = |shift: i64| ((v >> shift & 255) * 7 + 127) / 255;
                    self.bytes(&((part(0) << 9 | part(8) << 5 | part(16) << 1) as u16).to_be_bytes())?;
                }
            }
            // How many, how big, and what about: once round, as bytes or words.
            "sine" => {
                let n = split(args).iter().map(|e| self.number(e)).collect::<Res<Vec<_>>>()?;
                let [count, size_, ..] = n[..] else { return Err("It needs how many, and how big.".into()) };
                for i in 0..count.clamp(1, 4096) {
                    let v = ((i as f64 / count as f64 * std::f64::consts::TAU).sin() * size_ as f64).round() as i64 + n.get(2).copied().unwrap_or(0);
                    self.bytes(&v.to_be_bytes()[if size == Some(b'b') { 7 } else { 6 }..])?;
                }
            }
            // Rows of dots, a digit each: every eight make tiles. After SPRITE and how tall, it's
            // that many rows, and the tiles go down and then across.
            "sprite" => self.tall = self.number(args)?.clamp(8, 256) as usize & !7,
            "gfx" => {
                let row: Option<Vec<u8>> = args.trim().trim_matches('"').chars().map(|c| if c == '.' { Some(0) } else { c.to_digit(16).map(|d| d as u8) }).collect();
                let row = row.ok_or("Dots are digits, a to f, or full stops.")?;
                let wide = row.len();
                if wide == 0 || wide % 8 != 0 || self.rows.first().is_some_and(|r| r.len() != wide) {
                    return Err("A row’s eight dots, or a multiple of it, and all of a picture’s rows are as long.".into());
                }
                self.rows.push(row);
                if self.rows.len() == self.tall {
                    self.tall = 8;
                    let rows = std::mem::take(&mut self.rows);
                    for (x, block) in (0..wide / 8).flat_map(|x| rows.chunks(8).map(move |b| (x, b))) {
                        for r in block {
                            self.bytes(&r[x * 8..x * 8 + 8].chunks(2).map(|p| p[0] << 4 | p[1]).collect::<Vec<_>>())?;
                        }
                    }
                }
            }
            "dc" => {
                self.line_up(size)?;
                for e in split(args) {
                    let quoted = e.len() >= 2 && (e.starts_with('"') && e.ends_with('"') || e.starts_with('\'') && e.ends_with('\'')) && !e[1..e.len() - 1].contains(e.chars().next().unwrap());
                    if quoted && (size == Some(b'b') || e.chars().count() > 6) {
                        let mut b: Vec<u8> = e[1..e.len() - 1].chars().map(|c| c as u32 as u8).collect();
                        while b.len() as i64 % unit(size) != 0 {
                            b.push(0);
                        }
                        self.bytes(&b)?;
                    } else {
                        self.value(&e, size.unwrap_or(b'w'))?;
                    }
                }
            }
            _ => self.instruction(name, size, args)?,
        }
        if self.last && self.current == section && self.offset() > from {
            let length = self.offset() - from;
            self.p.lines.push(Line { section, offset: from, length, file: place.0, line: place.1, source: s.text.trim_end().to_string() });
        }
        Ok(())
    }

    /// Some of the other processor's code, to be copied to its memory: `z80` and the address it's for, if that isn't 0.
    fn sound(&mut self, lines: &[Src], at: &str, label: &str) -> Res<()> {
        if !label.is_empty() {
            self.here = self.position();
            self.place_label(label)?;
        }
        let at = if at.is_empty() { 0 } else { self.number(at)? as u16 };
        struct Outer<'a, 'b>(&'a Asm<'b>);
        impl Scope for Outer<'_, '_> {
            fn name(&self, n: &str) -> Option<i64> {
                self.0.label(n).ok().map(|v| v.v)
            }
            fn read(&self, _: u32, _: u32) -> u32 {
                0
            }
        }
        let text: Vec<_> = lines.iter().map(|l| (&*l.text, l.file, l.line)).collect();
        let p = z80asm::block(&text, &self.p.files, at, &Outer(self)).map_err(|e| format!("\u{1}{e}"))?;
        for l in &p.lines {
            self.bytes(&l.bytes)?;
            if self.last && !l.bytes.is_empty() {
                self.p.sound.push((SOUND + l.address as u32, l.bytes.len() as u32, l.file, l.line));
            }
        }
        for (n, a) in &p.labels {
            // (Where the 68000 finds them.)
            self.define(n, Val { v: SOUND as i64 + *a as i64, ..Default::default() }, true)?;
        }
        Ok(())
    }

    /// With the names given to registers put back to what they are.
    fn unalias(&self, text: &str) -> String {
        if self.aliases.is_empty() {
            return text.into();
        }
        let (mut out, mut word, mut quote) = (String::new(), String::new(), None);
        for c in text.chars().chain(['\0']) {
            if quote.is_none() && (c.is_ascii_alphanumeric() || c == '_') {
                word.push(c);
                continue;
            }
            out += self.aliases.get(&word.to_ascii_lowercase()).unwrap_or(&word);
            word.clear();
            match quote {
                Some(q) if q == c => quote = None,
                None if c == '"' || c == '\'' => quote = Some(c),
                _ => {}
            }
            if c != '\0' {
                out.push(c);
            }
        }
        out
    }

    fn line_up(&mut self, size: Option<u8>) -> Res<()> {
        if size != Some(b'b') && self.offset() & 1 != 0 {
            return Err("Words have to be at even addresses: put EVEN before it.".into());
        }
        Ok(())
    }

    fn place_label(&mut self, label: &str) -> Res<()> {
        let v = self.position();
        let n = label.trim_end_matches(':');
        if !n.starts_with('.') && !n.ends_with('$') {
            self.global = n.into();
        }
        self.define(n, v, false)
    }

    fn change_section(&mut self, op: &str, args: &str) -> Res<()> {
        let p = split(args);
        let (name, kind, org) = match op {
            "org" => {
                let at = self.number(args)? as u32;
                (format!("org{at:x}"), Kind::Code, Some(at))
            }
            "section" => {
                let kind = p.get(1).map(|s| s.to_ascii_lowercase()).unwrap_or("code".into());
                let k = match kind.split('_').next().unwrap() {
                    "code" | "text" => Kind::Code,
                    "data" => Kind::Data,
                    "bss" => Kind::Bss,
                    _ => return Err(format!("“{kind}” isn’t a sort of section: they’re code, data and bss.")),
                };
                (unquote(p.first().ok_or("The section needs a name.")?), k, None)
            }
            _ => (op.into(), if op.starts_with("code") { Kind::Code } else if op.starts_with("data") { Kind::Data } else { Kind::Bss }, None),
        };
        // (An empty one to begin with isn't worth keeping.)
        let s = &self.p.sections[self.current];
        if self.p.sections.len() == 1 && s.data.is_empty() && s.size == 0 && !self.order.iter().any(|n| self.new[n].section == Some(0)) {
            self.p.sections[0] = Section { name, kind, org, ..Default::default() };
            return Ok(());
        }
        match self.p.sections.iter().position(|s| s.name == name && s.kind == kind && s.org == org) {
            Some(i) => self.current = i,
            None => {
                self.p.sections.push(Section { name, kind, org, ..Default::default() });
                self.current = self.p.sections.len() - 1;
            }
        }
        Ok(())
    }

    fn expand(&mut self, name: &str, size: Option<u8>, args: &str, place: (usize, u32)) -> Res<()> {
        let m = self.macros[name].clone();
        self.expansions += 1;
        let n = self.expansions;
        let args: Vec<String> = split(args).into_iter().map(|a| if a.starts_with('<') && a.ends_with('>') { a[1..a.len() - 1].to_string() } else { a }).collect();
        let body: Vec<Src> = m.body.iter().map(|l| {
            let mut out = String::new();
            let mut c = l.text.chars().peekable();
            while let Some(x) = c.next() {
                if x != '\\' {
                    out.push(x);
                    continue;
                }
                match c.next() {
                    Some('@') => out += &format!("_{n:03}"),
                    Some('0') => out.push(size.unwrap_or(b'w') as char),
                    Some('#') => out += &args.len().to_string(),
                    Some(d) if d.is_ascii_alphanumeric() => {
                        let i = d.to_digit(36).unwrap() as usize;
                        out += args.get(i - 1).map_or("", |s| s);
                    }
                    Some(d) => {
                        out.push('\\');
                        out.push(d);
                    }
                    None => out.push('\\'),
                }
            }
            Src { text: out.into(), ..l.clone() }
        }).collect();
        let r = self.run(&body, Some(place));
        self.leave = false;
        r
    }
}

fn skip(c: &[char], at: &mut usize) {
    while c.get(*at).is_some_and(|c| c.is_whitespace()) {
        *at += 1;
    }
}
fn unquote(s: &str) -> String {
    let t = s.trim();
    t.trim_matches(|c| c == '"' || c == '\'').to_string()
}
/// A line without its comment.
fn strip(t: &str) -> &str {
    if t.starts_with('*') || t.trim_start().starts_with([';', '*']) {
        return "";
    }
    let mut quote = None;
    for (i, c) in t.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, ';') => return &t[..i],
            _ => {}
        }
    }
    t
}
/// Label, operation, and operands: with whatever's after the operands, which is a comment, gone.
fn fields(t: &str) -> (&str, &str, &str) {
    let (label, rest) = if t.starts_with(|c: char| c.is_whitespace()) {
        let r = t.trim_start();
        // (An indented label has a colon.)
        match r.find(|c: char| !is_name(c)) {
            Some(i) if r[i..].starts_with(':') && i > 0 => (&r[..i], r[i..].trim_start_matches(':')),
            _ => ("", r),
        }
    } else {
        let i = t.find(|c: char| !is_name(c) && c != '\\').unwrap_or(t.len());
        (&t[..i], t[i..].trim_start_matches(':'))
    };
    let rest = rest.trim_start();
    if let Some(r) = rest.strip_prefix("==") {
        return (label, "=", r.trim());
    }
    if let Some(r) = rest.strip_prefix('=') {
        return (label, "=", r.trim());
    }
    let i = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let (op, args) = (&rest[..i], rest[i..].trim_start());
    // Operands end at a space that isn't in quotes or brackets, or by an operator or comma.
    let (mut quote, mut depth) = (None, 0);
    let b: Vec<(usize, char)> = args.char_indices().collect();
    let mut end = args.len();
    for (k, (i, c)) in b.iter().enumerate() {
        match (quote, *c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(*c),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth -= 1,
            (None, c) if c.is_whitespace() && depth == 0 => {
                let after = b[k..].iter().find(|x| !x.1.is_whitespace()).map(|x| x.1);
                let before = args[..*i].trim_end().chars().last();
                let joins = |c: Option<char>| c.is_some_and(|c| ",+-*/&|^=<>!%~".contains(c));
                // (`a * b` is a sum. But a comment can start with a star, or a dash, if there's nothing joining it on.)
                let next_plain = b[k..].iter().skip_while(|x| x.1.is_whitespace()).nth(1).map(|x| x.1);
                let run_on = joins(before) || after == Some(',') || joins(after) && next_plain.is_some_and(|c| c.is_whitespace() || c == '=' || c == '<' || c == '>' || c == '&' || c == '|');
                if !run_on {
                    end = *i;
                    break;
                }
            }
            _ => {}
        }
    }
    (label, op, args[..end].trim())
}

fn go(first: &mut dyn FnMut(&mut Asm) -> Res<Vec<Src>>, at: Option<u32>, scope: &dyn Scope) -> Res<Program> {
    let start = || Program { sections: vec![Section { name: "code".into(), org: at, ..Default::default() }], ..Default::default() };
    let mut a = Asm {
        scope, p: start(), current: 0, old: HashMap::new(), new: HashMap::new(), sets: HashSet::new(), order: vec![], global: String::new(), macros: HashMap::new(), cache: HashMap::new(), expansions: 0, rs: 0, wide: HashSet::new(),
        branches: 0, last: false, aliases: HashMap::new(), code: vec![], code_relocs: vec![], depth: 0, stop: false, leave: false, rows: vec![], tall: 8, grew: false, here: Val::default(), lines_left: 20_000_000,
    };
    let lines = first(&mut a).map_err(|e| e.trim_start_matches('\u{1}').to_string())?;
    let mut settled = 0;
    for pass in 0..200 {
        let files = std::mem::take(&mut a.p.files);
        a.p = Program { files, ..start() };
        a.old = std::mem::take(&mut a.new);
        a.sets.clear();
        a.order.clear();
        a.macros.clear();
        a.global.clear();
        a.aliases.clear();
        a.leave = false;
        (a.rows, a.tall) = (vec![], 8);
        (a.current, a.expansions, a.rs, a.branches, a.depth, a.stop, a.grew) = (0, 0, 0, 0, 0, false, false);
        a.last = settled > 0;
        a.run(&lines, None).map_err(|e| e.trim_start_matches('\u{1}').to_string())?;
        if a.last {
            break;
        }
        if !a.grew && a.new == a.old {
            settled = 1;
        } else if pass == 198 {
            return Err("It won’t settle down: something’s size depends on itself.".into());
        }
    }
    // An absolute section's labels are addresses.
    for n in &a.order {
        let v = a.new[n];
        a.p.labels.push((n.clone(), v.section, v.v as u32));
    }
    Ok(a.p)
}

pub fn assemble(text: &str, at: Option<u32>, scope: &dyn Scope) -> Res<Program> {
    // (Without margins, since a line on its own will be typed without one.)
    let known = |w: &str| {
        let w = w.to_ascii_lowercase();
        let n = w.split('.').next().unwrap();
        isa::table().iter().any(|o| o.name == n) || matches!(n, "dc" | "ds" | "dcb" | "even" | "section" | "add" | "dbra" | "include" | "incbin" | "macro" | "endm" | "rept" | "endr" | "org") || CC.iter().any(|c| n == format!("b{c}"))
    };
    let text: String = text.lines().map(|l| {
        let first = l.split_whitespace().next().unwrap_or("");
        if !l.starts_with(char::is_whitespace) && known(first) { format!(" {l}\n") } else { format!("{l}\n") }
    }).collect();
    go(&mut |a| Ok(a.lines_of(&text, "")), at, scope)
}
pub fn assemble_file(path: &Path, scope: &dyn Scope) -> Res<Program> {
    go(&mut |a| a.load(path), None, scope)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disasm::disassemble;
    struct S;
    impl Scope for S {
        fn name(&self, _: &str) -> Option<i64> {
            None
        }
        fn read(&self, _: u32, _: u32) -> u32 {
            0
        }
    }
    fn words(p: &Program) -> Vec<u16> {
        p.place(&p.fixed().unwrap()).concat_words()
    }
    trait Concat {
        fn concat_words(self) -> Vec<u16>;
    }
    impl Concat for Vec<(u32, Vec<u8>)> {
        fn concat_words(self) -> Vec<u16> {
            self.into_iter().flat_map(|x| x.1).collect::<Vec<_>>().chunks(2).map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect()
        }
    }

    /// Everything the disassembler can say, the assembler understands: and it's the same instruction.
    #[test]
    fn round_trip() {
        let mut seed = 1u32;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as u16
        };
        let (mut tried, mut bad) = (0, vec![]);
        for op in 0..=0xFFFFu16 {
            for _ in 0..2 {
                let w = [op, random(), random(), random(), random(), random(), random(), random(), random(), random(), random()];
                let i = disassemble(0x10000, &|a| w[(a as usize - 0x10000) / 2 % 11], &|_| None);
                if i.text.starts_with("dc.w") || i.text.contains("(pc") {
                    continue;
                }
                tried += 1;
                let again = match assemble(&i.text, Some(0x10000), &S) {
                    Ok(p) => {
                        let v = words(&p);
                        disassemble(0x10000, &|a| v.get((a as usize - 0x10000) / 2).copied().unwrap_or(0), &|_| None).text
                    }
                    Err(e) => e,
                };
                // (Either of these will do.)
                let either = |s: &str| s.replace("addi", "add").replace("subi", "sub").replace("cmpi", "cmp").replace("andi", "and").replace("ori", "or").split_whitespace().collect::<Vec<_>>().join(" ");
                if either(&again) != either(&i.text) {
                    bad.push(format!("{:04x?}  {}  ->  {again}", i.words, i.text));
                }
            }
        }
        let mut kinds = std::collections::BTreeMap::new();
        for b in &bad {
            kinds.entry(b.split("  ").nth(1).unwrap().split('.').next().unwrap().to_string()).or_insert(b);
        }
        assert!(bad.is_empty(), "{} of {tried}:\n{}", bad.len(), kinds.values().map(|s| s.as_str()).collect::<Vec<_>>().join("\n"));
    }

    #[test]
    fn programs() {
        let p = assemble("\
start:  moveq   #0,d0           ; a comment
        lea     table(pc),a0
.loop   add.w   (a0)+,d0  another comment
        dbf     d1,.loop
        bne     start
        beq     far
        move.w  #size*2+(1<<3),d2
twice   macro
        add.\\0  \\1,\\1
        endm
        twice.l d3
        ifd     start
        rept    2
        nop
        endr
        else
        illegal
        endc
        move.l  #far,-(sp)
        move.w  4(a0,d1.w),(table).l
        rts
table   dc.w    1,2,3,'AB'
size    equ     *-table
text    dc.b    \"Hello, world\",0
        even
        ds.b    200
far     rts", Some(0x1000), &S).unwrap();
        let w = words(&p);
        let far = p.labels.iter().find(|l| l.0 == "far").unwrap().2;
        assert_eq!(&w[..5], [0x7000, 0x41FA, 0x0028, 0xD058, 0x51C9]);
        assert_eq!(w[5], 0xFFFC);
        assert_eq!(w[6] >> 8, 0x66);
        assert_eq!(w[7], 0x6700);
        assert_eq!((w[9], w[10]), (0x343C, 24));
        assert_eq!(&w[11..14], [0xD683, 0x4E71, 0x4E71]);
        assert_eq!((w[14], (w[15] as u32) << 16 | w[16] as u32), (0x2F3C, far));
        assert_eq!(*w.last().unwrap(), 0x4E75);
        for (bad, why) in [("  frob d0", "frob"), ("  move.b a0,d0", "operands"), ("  bra nowhere", "nowhere"), ("  moveq #200,d0", "range"), ("  dc.w 1/0", "zero")] {
            let e = assemble(bad, Some(0), &S).unwrap_err();
            assert!(e.contains(why) && e.contains("line 1"), "{e}");
        }
        // Names for registers, leaving a macro, and the other processor's code.
        let p = assemble("\
count   equr    d3
saved   reg     d0-d2/a0
two     macro
        nop
        ifc     '\\1',''
        mexit
        endc
        nop
        endm
        moveq   #1,count
        movem.l saved,-(sp)
        two
        two     x
        move.b  #1,song
driver  z80
        ld      a,(song)
loop:   jr      loop
song:   db      0
        endz80
        even", Some(0x1000), &S).unwrap();
        assert_eq!(words(&p), [0x7601, 0x48E7, 0xE080, 0x4E71, 0x4E71, 0x4E71, 0x13FC, 1, 0x00A0, 0x0005, 0x3A05, 0x0018, 0xFE00]);
        assert_eq!(p.sound.iter().map(|l| (l.0, l.1, l.3)).collect::<Vec<_>>(), [(0xA0_0000, 3, 16), (0xA0_0003, 2, 17), (0xA0_0005, 1, 18)]);
        // Sections, and addresses across them.
        let p = assemble(" section a,code\n lea x,a0\n rts\n section b,data_c\n dc.w 5\nx dc.l x\n section c,bss\ny ds.l 4", None, &S).unwrap();
        assert_eq!(p.sections.iter().map(|s| (s.data.len(), s.size)).collect::<Vec<_>>(), [(8, 0), (6, 0), (0, 16)]);
        assert_eq!((p.sections[0].relocs.clone(), p.sections[1].relocs.clone()), (vec![(2, 1)], vec![(2, 1)]));
    }
}
