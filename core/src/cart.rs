//! Cartridges: what files come wrapped in, what the ROM's header says, and
//! what else is on the cartridge.

use crate::eeprom::Wiring;
use std::io::Read;
use std::path::Path;

/// What a cartridge keeps saved games in.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Save {
    None,
    /// Memory with a battery: its first and last addresses. It can be on only one half of the bus.
    Ram { from: u32, to: u32, odd: bool, even: bool },
    Eeprom(Wiring),
}

#[derive(Clone)]
pub struct Cart {
    pub rom: Vec<u8>,
    pub title: String,
    /// The name it had in Japan.
    pub domestic: String,
    /// J, U and E, as many as it's for.
    pub region: String,
    pub code: String,
    pub maker: String,
    pub version: String,
    /// What it says it uses: J for a pad, 6 for a six-button one, M for a mouse and so on.
    pub devices: String,
    pub checksum: u16,
    /// Whether what's in it adds up to what it says.
    pub sound: bool,
    pub save: Save,
    pub banked: bool,
    /// A chip or a machine it needs that there's no emulation of.
    pub needs: Option<&'static str>,
    /// A number that's different for every ROM.
    pub id: u32,
}

const BIGGEST: usize = 32 << 20;

impl Cart {
    pub fn open(path: &Path) -> Result<Cart, String> {
        let b = std::fs::read(path).map_err(|e| format!("“{}” can’t be read: {e}.", path.file_name().unwrap_or_default().to_string_lossy()))?;
        Cart::new(&b)
    }

    /// From a file's bytes: a ROM, or a ZIP or gzip with one in.
    pub fn new(b: &[u8]) -> Result<Cart, String> {
        let b = unwrap(b)?;
        let named = |b: &[u8], at: usize| b.get(at..at + 16).is_some_and(|b| b.windows(4).any(|w| w == b"SEGA"));
        let mut rom = if !named(&b, 0x100) && (b.len() % 0x4000 == 512 || b.get(8..10) == Some(&[0xAA, 0xBB])) && b.len() > 0x4000 { untangle(&b[512..]) } else { b.to_vec() };
        if !named(&rom, 0x100) && rom.get(0x100..0x104) == Some(b"ESAG") {
            rom.chunks_exact_mut(2).for_each(|c| c.swap(0, 1));
        }
        if rom.len() & 1 != 0 {
            rom.push(0xFF);
        }
        if rom.len() > BIGGEST {
            return Err("It’s too big to be a Mega Drive ROM.".into());
        }
        let start = rom.get(4..8).map_or(0, |b| u32::from_be_bytes(b.try_into().unwrap())) & 0xFF_FFFF;
        if rom.len() < 0x200 || !named(&rom, 0x100) && (start & 1 != 0 || start < 8 || start as usize >= rom.len()) {
            return Err("It doesn’t look like a Mega Drive ROM: there’s nothing in it to say where to start.".into());
        }
        let text = |from: usize, to: usize| tidy(&rom[from..to]);
        let long = |at: usize| u32::from_be_bytes(rom[at..at + 4].try_into().unwrap());
        let console = text(0x100, 0x110);
        let serial = text(0x180, 0x18E);
        let (code, version) = serial.rsplit_once('-').filter(|v| v.1.len() == 2 && v.1.bytes().all(|b| b.is_ascii_digit())).map_or((serial.clone(), String::new()), |(a, b)| (a.to_string(), b.to_string()));
        let code = code.split_once(' ').filter(|c| c.0.len() == 2).map_or(code.clone(), |c| c.1.trim().to_string());
        let (domestic, overseas) = (text(0x120, 0x150), text(0x150, 0x180));
        let title = if overseas.is_empty() { domestic.clone() } else { overseas };
        let needs = if console.starts_with("SEGA 32X") {
            Some("the 32X")
        } else if matches!(code.as_str(), "MK-1229" | "G-7001") {
            Some("the SVP chip that was in its cartridge")
        } else {
            None
        };
        let save = Wiring::of(&code).map(Save::Eeprom).unwrap_or_else(|| {
            if &rom[0x1B0..0x1B2] != b"RA" {
                return Save::None;
            }
            let (kind, from, to) = (rom[0x1B2], long(0x1B4), long(0x1B8));
            if kind == 0xE8 {
                return Save::Eeprom(Wiring::SEGA);
            }
            // (Some say nonsense: they've what nearly everything has.)
            let (from, to) = if from < 0x20_0000 || to < from || to > 0x3F_FFFF || to - from > 0xF_FFFF { (0x20_0001, 0x20_FFFF) } else { (from, to) };
            let (odd, even) = match kind >> 3 & 3 { 2 => (false, true), 3 => (true, false), _ => (true, true) };
            Save::Ram { from: from & !1, to: to | 1, odd, even }
        });
        let checksum = u16::from_be_bytes([rom[0x18E], rom[0x18F]]);
        let sum = rom[0x200..].chunks(2).fold(0u16, |s, w| s.wrapping_add((w[0] as u16) << 8 | w[1] as u16));
        let banked = console.starts_with("SEGA SSF") || rom.len() > 0x40_0000;
        Ok(Cart {
            title, domestic, region: regions(&rom[0x1F0..0x1F3]), maker: text(0x110, 0x120), devices: text(0x190, 0x1A0).replace(' ', ""), code, version, checksum, sound: sum == checksum, save, banked, needs,
            id: rom.iter().fold(0x811C_9DC5u32, |h, b| (h ^ *b as u32).wrapping_mul(0x0100_0193)), rom,
        })
    }

    pub fn region_name(&self) -> String {
        if self.region.len() == 3 {
            return "World".into();
        }
        self.region.chars().map(|c| match c { 'J' => "Japan", 'U' => "America", _ => "Europe" }).collect::<Vec<_>>().join(" and ")
    }
    pub fn battery(&self) -> bool {
        self.save != Save::None
    }
    /// How much there is for saved games.
    pub fn save_size(&self) -> usize {
        match self.save {
            Save::None => 0,
            Save::Ram { from, to, .. } => (to - from + 1) as usize,
            Save::Eeprom(w) => w.size,
        }
    }
    pub fn layout_name(&self) -> &'static str {
        if self.banked { "Banked" } else { "Plain" }
    }
}

/// Letters, or a digit whose bits are Japan, (nothing), America and Europe.
fn regions(b: &[u8]) -> String {
    let letters: String = "JUE".chars().filter(|c| b.contains(&(*c as u8))).collect();
    if !letters.is_empty() {
        return letters;
    }
    let v = (b[0] as char).to_digit(16).unwrap_or(0);
    let s: String = [(0, 'J'), (2, 'U'), (3, 'E')].iter().filter(|(i, _)| v >> i & 1 != 0).map(|x| x.1).collect();
    if s.is_empty() { "JUE".into() } else { s }
}

/// A copier's file: every 16K has its odd bytes first, then its even ones.
fn untangle(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    for block in b.chunks(0x4000) {
        let half = block.len() / 2;
        out.extend((0..half).flat_map(|i| [block[half + i], block[i]]));
    }
    out
}

fn tidy(b: &[u8]) -> String {
    let s: String = b.iter().map(|c| if (32..=126).contains(c) { *c as char } else { ' ' }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a file's name is one a ROM might have.
pub fn is_rom_name(n: &str) -> bool {
    let l = n.to_lowercase();
    [".md", ".gen", ".smd", ".bin"].iter().any(|e| l.ends_with(e))
}

fn unwrap(b: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>, String> {
    if b.starts_with(&[0x1F, 0x8B]) {
        let mut out = vec![];
        flate2::read::GzDecoder::new(b).take(BIGGEST as u64 + 1024).read_to_end(&mut out).map_err(|_| "It’s compressed, but damaged.")?;
        return Ok(out.into());
    }
    if b.starts_with(b"PK\x03\x04") {
        return unzip(b).map(Into::into);
    }
    if b.starts_with(b"7z\xBC\xAF") {
        return Err("It’s a 7-Zip archive: take the ROM out of it first.".into());
    }
    Ok(b.into())
}

/// The ROM in a ZIP: the first file that's called one, or else the biggest.
fn unzip(b: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || "The ZIP’s damaged.".to_string();
    let le = |at: usize, n: usize| b.get(at..at + n).map(|b| b.iter().rev().fold(0usize, |v, b| v << 8 | *b as usize)).ok_or_else(bad);
    let end = (0..=b.len().saturating_sub(22)).rev().take(70_000).find(|i| b[*i..].starts_with(b"PK\x05\x06")).ok_or_else(bad)?;
    let (n, mut at) = (le(end + 10, 2)?, le(end + 16, 4)?);
    let mut best: Option<(bool, usize, usize, usize, usize)> = None;
    for _ in 0..n {
        if b.get(at..at + 4) != Some(b"PK\x01\x02") {
            return Err(bad());
        }
        let (method, packed, size, name, local) = (le(at + 10, 2)?, le(at + 20, 4)?, le(at + 24, 4)?, le(at + 28, 2)?, le(at + 42, 4)?);
        let text = String::from_utf8_lossy(b.get(at + 46..at + 46 + name).ok_or_else(bad)?).to_string();
        at += 46 + name + le(at + 30, 2)? + le(at + 32, 2)?;
        let is = is_rom_name(&text);
        if !text.ends_with('/') && best.is_none_or(|x| (is, size) > (x.0, x.2)) {
            best = Some((is, packed, size, method, local));
        }
    }
    let (_, packed, size, method, local) = best.ok_or("There’s nothing in the ZIP.")?;
    let from = local + 30 + le(local + 26, 2)? + le(local + 28, 2)?;
    let d = b.get(from..from + packed).ok_or_else(bad)?;
    match method {
        0 => Ok(d.to_vec()),
        8 => {
            let mut v = vec![];
            flate2::read::DeflateDecoder::new(d).take(size.min(BIGGEST + 1024) as u64).read_to_end(&mut v).map_err(|_| bad())?;
            Ok(v)
        }
        _ => Err("The ZIP’s compressed in a way that isn’t supported.".into()),
    }
}
