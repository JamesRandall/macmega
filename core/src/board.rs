//! Everything the processors are plugged into: memory, the two buses and
//! what's on them, and how long it all takes. Time's counted in clocks of the
//! crystal everything's divided down from.

use crate::cart::{Cart, Save};
use crate::cpu;
use crate::eeprom::Eeprom;
use crate::pads::Port;
use crate::sound::Sound;
use crate::state::{State, Sync};
use crate::vdp::{Dma, Vdp};
use crate::z80::{self, Z80};
use std::sync::Arc;

pub const NTSC_HZ: u64 = 53_693_175;
pub const PAL_HZ: u64 = 53_203_424;
pub use crate::vdp::LINE;
/// Master clocks in one of the 68000's, and one of the Z80's.
pub const CPU: u64 = 7;
pub const Z: u64 = 15;
/// The 68000's memory needs refreshing every so often, which takes two clocks from whatever's using it.
const REFRESH: u64 = 128 * CPU;

/// A stretch of memory the debugger's interested in.
pub struct Watch {
    pub id: u32,
    pub from: u32,
    pub length: u32,
    pub read: bool,
    pub write: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Who {
    Main,
    Z80,
    Dma,
}
/// Something that touched it.
pub struct Seen {
    pub id: u32,
    pub address: u32,
    pub size: u8,
    pub was: u16,
    pub value: u16,
    pub write: bool,
    pub who: Who,
}

pub struct Board {
    pub cart: Arc<Cart>,
    pub ram: Box<[u8; 0x1_0000]>,
    /// The Z80's own.
    pub zram: Box<[u8; 0x2000]>,
    /// The cartridge's, for saved games.
    pub save: Vec<u8>,
    pub eeprom: Eeprom,
    /// Which 512K of the ROM's in each eighth of its space.
    pub banks: [u8; 8],
    /// Whether the cartridge's memory is in front of its ROM.
    pub save_on: bool,

    pub vdp: Vdp,
    pub sound: Sound,
    pub z80: Z80,
    pub z_now: u64,
    /// The 68000 wants the Z80's bus; and has the Z80 held in reset.
    pub bus_asked: bool,
    pub z_reset: bool,
    /// Which 32K of the 68000's memory the Z80 can see.
    pub z_bank: u16,
    z_interrupt: u64,

    pub now: u64,
    pub ports: [Port; 3],
    refresh_at: u64,
    /// Clocks the Z80's had the 68000's bus for, that the 68000's yet to notice.
    owed: u64,
    /// What was last on the bus, which is what's read where there's nothing.
    open: u16,
    pub overseas: bool,

    // Not the machine's.
    pub watches: Vec<Watch>,
    pub seen: Vec<Seen>,
}

impl Board {
    pub fn new(cart: Arc<Cart>, overseas: bool, pal: bool) -> Board {
        let hz = if pal { PAL_HZ } else { NTSC_HZ };
        // (Used, it goes in front of the ROM; and where there's no ROM behind it, it always is.)
        let save_on = match cart.save { Save::Ram { from, .. } => cart.rom.len() <= from as usize, _ => true };
        Board {
            ram: vec![0; 0x1_0000].into_boxed_slice().try_into().unwrap(), zram: vec![0; 0x2000].into_boxed_slice().try_into().unwrap(), save: vec![0xFF; cart.save_size()], eeprom: Eeprom::new(), banks: [0, 1, 2, 3, 4, 5, 6, 7], save_on, cart,
            vdp: Vdp::new(pal), sound: Sound::new(hz), z80: Z80::default(), z_now: 0, bus_asked: false, z_reset: true, z_bank: 0, z_interrupt: u64::MAX,
            now: 0, ports: [Port::new(1), Port::new(1), Port::new(0)], refresh_at: REFRESH, owed: 0, open: 0, overseas, watches: vec![], seen: vec![],
        }
    }
    pub fn pal(&self) -> bool {
        self.vdp.pal
    }
    pub fn hz(&self) -> u64 {
        if self.pal() { PAL_HZ } else { NTSC_HZ }
    }
    pub fn refresh_rate(&self) -> f64 {
        self.hz() as f64 / LINE as f64 / if self.pal() { 313.0 } else { 262.0 }
    }

    // MARK: Time

    #[inline(always)]
    fn pass(&mut self, clocks: u64) {
        self.now += clocks * CPU + std::mem::take(&mut self.owed);
        if self.now >= self.vdp.event {
            self.catch_vdp();
        }
    }
    /// An access to anything with memory in it.
    #[inline(always)]
    fn access(&mut self) {
        self.pass(4);
        if self.now >= self.refresh_at {
            self.refresh_at = self.now + REFRESH;
            self.now += 2 * CPU;
        }
    }
    fn catch_vdp(&mut self) {
        let was = self.vdp.frame_number;
        self.vdp.run(self.now);
        if self.vdp.frame_number != was {
            // It interrupts the Z80 too, for as long as a line.
            self.z_interrupt = self.vdp.line_start + if self.vdp.line == self.vdp.height() { 788 } else { 0 };
        }
    }

    /// Whether the 68000 has the Z80's bus.
    pub fn has_bus(&self) -> bool {
        self.bus_asked && !self.z_reset
    }

    /// Brings the Z80 up to now.
    pub fn catch_up(&mut self) {
        if self.bus_asked || self.z_reset {
            self.z_now = self.z_now.max(self.now);
            return;
        }
        if self.z_now >= self.now {
            return;
        }
        let mut z = std::mem::take(&mut self.z80);
        while self.z_now < self.now {
            z.step(&mut Lines(self));
        }
        self.z80 = z;
    }

    /// A DMA from memory has the 68000 stopped: goes on with it for up to a line.
    pub fn copy(&mut self) {
        let until = self.vdp.line_start + LINE;
        while self.vdp.dma == Dma::Memory && self.now < until {
            self.now = self.now.max(self.vdp.wants());
            let a = self.vdp.dma_source() & 0xFF_FFFF;
            let v = match a >> 20 {
                0..=9 => self.cart16(a),
                0xE | 0xF => self.ram16(a),
                _ => self.open,
            };
            if !self.watches.is_empty() {
                self.watch(a, 2, v, false, Who::Dma);
            }
            self.vdp.give(self.now, v);
        }
        self.catch_vdp();
        self.refresh_at = self.now + REFRESH;
    }

    // MARK: Memory

    #[inline(always)]
    fn ram16(&self, a: u32) -> u16 {
        let i = a as usize & 0xFFFE;
        (self.ram[i] as u16) << 8 | self.ram[i | 1] as u16
    }

    /// Where an address on the cartridge is in the ROM's file.
    #[inline(always)]
    pub fn rom_offset(&self, a: u32) -> Option<usize> {
        let a = a as usize & 0xFF_FFFF;
        let mut at = a;
        if self.cart.banked {
            if a >= 0x40_0000 {
                return None;
            }
            at = (self.banks[a >> 19] as usize) << 19 | a & 0x7_FFFF;
        }
        if at < self.cart.rom.len() {
            return Some(at);
        }
        // It repeats, if it's small.
        let i = at & (self.cart.rom.len().next_power_of_two() - 1);
        (a < 0x40_0000 && i < self.cart.rom.len()).then_some(i)
    }
    /// Where an address is in the cartridge's own memory, if that's what's there.
    #[inline(always)]
    pub fn save_offset(&self, a: u32) -> Option<usize> {
        match self.cart.save {
            Save::Ram { from, to, odd, even } if self.save_on && a >= from && a <= to => (if a & 1 != 0 { odd } else { even }).then_some((a - from) as usize),
            _ => None,
        }
    }
    fn eeprom_read(&self, a: u32) -> Option<u8> {
        match self.cart.save {
            Save::Eeprom(w) if a & !1 == w.output.0 & !1 => Some(if a == w.output.0 { (self.eeprom.out as u8) << w.output.1 } else { 0 }),
            _ => None,
        }
    }

    #[inline(always)]
    fn cart16(&self, a: u32) -> u16 {
        let a = a & 0xFF_FFFE;
        if self.cart.save != Save::None && a >= 0x20_0000 {
            return (self.cart8(a) as u16) << 8 | self.cart8(a | 1) as u16;
        }
        match self.rom_offset(a) {
            Some(i) => (self.cart.rom[i] as u16) << 8 | self.cart.rom[i | 1] as u16,
            None => 0xFFFF,
        }
    }
    fn cart8(&self, a: u32) -> u8 {
        if let Save::Ram { from, to, .. } = self.cart.save {
            if self.save_on && a >= from && a <= to {
                return self.save_offset(a).map_or(0xFF, |i| self.save[i]);
            }
        }
        self.eeprom_read(a).unwrap_or_else(|| self.rom_offset(a).map_or(0xFF, |i| self.cart.rom[i]))
    }
    fn write_cart(&mut self, a: u32, v: u16, high: bool, low: bool) {
        for (on, a, v) in [(high, a & !1, (v >> 8) as u8), (low, a | 1, v as u8)] {
            if let Some(i) = self.save_offset(a).filter(|_| on) {
                self.save[i] = v;
            }
        }
        if let Save::Eeprom(w) = self.cart.save {
            let line = |l: (u32, u8)| if l.0 & 1 == 0 { (high && a & !1 == l.0).then_some(v >> 8 >> l.1 & 1 != 0) } else { (low && a | 1 == l.0).then_some(v >> l.1 & 1 != 0) };
            let (clock, data) = (line(w.clock), line(w.input));
            if clock.is_some() || data.is_some() {
                self.eeprom.set_some(&w, &mut self.save, data, clock);
            }
        }
    }

    /// The 68000's side of everything that isn't ROM or RAM. A byte's read as half of a word.
    fn read_io(&mut self, a: u32) -> u16 {
        match a >> 16 {
            0xA0 => {
                self.now += CPU;
                self.catch_up();
                if !self.has_bus() {
                    return self.open;
                }
                // It's an eight-bit bus: both halves get the same.
                let v = self.z_read(a as u16, self.now);
                (v as u16) << 8 | v as u16
            }
            0xA1 => match a & 0xFFFE {
                0..=0x1F => {
                    let v = self.controller_read(a >> 1 & 15);
                    (v as u16) << 8 | v as u16
                }
                0x1100 => {
                    self.catch_up();
                    self.open & 0xFEFF | (!self.has_bus() as u16) << 8
                }
                _ => self.open,
            },
            0xC0..=0xDF if a & 0xE0 == 0 => match a & 0x1E {
                0 | 2 => {
                    let (v, at) = self.vdp.read_data(self.now);
                    self.now = at;
                    v
                }
                4 | 6 => self.vdp.status(self.now) & 0x3FF | self.open & 0xFC00,
                8..=15 => self.vdp.counters(self.now),
                _ => self.open,
            },
            _ => self.open,
        }
    }

    fn write_io(&mut self, a: u32, v: u16, high: bool, low: bool) {
        let byte = if high { (v >> 8) as u8 } else { v as u8 };
        match a >> 16 {
            0xA0 => {
                self.now += CPU;
                self.catch_up();
                if self.has_bus() {
                    self.z_write(if high { a & !1 } else { a | 1 } as u16, byte, self.now);
                }
            }
            0xA1 => match a & 0xFFFE {
                0..=0x1F if low => self.controller_write(a >> 1 & 15, v as u8),
                0x1100 if high => {
                    self.catch_up();
                    self.bus_asked = byte & 1 != 0;
                }
                0x1200 if high => {
                    self.catch_up();
                    let held = byte & 1 == 0;
                    if held && !self.z_reset {
                        // (It resets the FM chip as well.)
                        self.z80.reset();
                        self.sound.run(self.now);
                        self.sound.fm = Default::default();
                    }
                    self.z_reset = held;
                }
                0x30F0 if low => self.save_on = v & 1 != 0,
                0x30F2..=0x30FE if low && self.cart.banked => self.banks[(a >> 1 & 7) as usize] = v as u8 & 0x3F,
                _ => {}
            },
            0xC0..=0xDF if a & 0xE0 == 0 => {
                // Bytes go to both halves.
                let v = if high && low { v } else { byte as u16 * 0x101 };
                match a & 0x1E {
                    0 | 2 => self.now = self.vdp.write_data(self.now, v),
                    4 | 6 => {
                        self.vdp.write_control(self.now, v);
                    }
                    0x10..=0x17 if low => {
                        self.catch_up();
                        self.sound.write_psg(self.now, v as u8);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if self.now >= self.vdp.event {
            self.catch_vdp();
        }
    }

    pub fn version(&self) -> u8 {
        0x20 | (self.overseas as u8) << 7 | (self.pal() as u8) << 6
    }
    fn controller_read(&self, r: u32) -> u8 {
        match r {
            0 => self.version(),
            1..=3 => self.ports[r as usize - 1].read_data(self.now),
            4..=6 => self.ports[r as usize - 4].control,
            7 | 10 | 13 => 0xFF,
            9 | 12 | 15 => self.ports[(r as usize - 9) / 3].serial,
            _ => 0,
        }
    }
    fn controller_write(&mut self, r: u32, v: u8) {
        match r {
            1..=3 => self.ports[r as usize - 1].write_data(self.now, v),
            4..=6 => self.ports[r as usize - 4].write_control(self.now, v),
            9 | 12 | 15 => self.ports[(r as usize - 9) / 3].serial = v & 0xF8,
            _ => {}
        }
    }

    // MARK: The Z80's bus

    fn z_read(&mut self, a: u16, now: u64) -> u8 {
        match a {
            0..=0x3FFF => self.zram[a as usize & 0x1FFF],
            0x4000..=0x5FFF => self.sound.read_fm(now),
            0x7F00..=0x7F1F => {
                let v = match a & 0x1E {
                    4 | 6 => self.vdp.status(now),
                    8..=15 => self.vdp.counters(now),
                    _ => 0xFFFF,
                };
                if a & 1 != 0 { v as u8 } else { (v >> 8) as u8 }
            }
            0x8000.. => {
                let a = (self.z_bank as u32) << 15 | a as u32 & 0x7FFF;
                match a >> 20 {
                    0..=9 => self.cart8(a),
                    0xE | 0xF => self.ram[a as usize & 0xFFFF],
                    _ => 0xFF,
                }
            }
            _ => 0xFF,
        }
    }
    fn z_write(&mut self, a: u16, v: u8, now: u64) {
        match a {
            0..=0x3FFF => self.zram[a as usize & 0x1FFF] = v,
            0x4000..=0x5FFF => self.sound.write_fm(now, a as u8 & 3, v),
            0x6000..=0x60FF => self.z_bank = self.z_bank >> 1 | (v as u16 & 1) << 8,
            0x7F10..=0x7F17 if a & 1 != 0 => self.sound.write_psg(now, v),
            0x8000.. => {
                let a = (self.z_bank as u32) << 15 | a as u32 & 0x7FFF;
                match a >> 20 {
                    0..=9 => self.write_cart(a, v as u16 * 0x101, a & 1 == 0, a & 1 != 0),
                    0xE | 0xF => self.ram[a as usize & 0xFFFF] = v,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    /// The Z80's addresses, as the 68000 has them.
    fn from_z(&self, a: u16) -> u32 {
        match a {
            0..=0x3FFF => 0xA0_0000 | a as u32 & 0x1FFF,
            0x8000.. => self.canonical((self.z_bank as u32) << 15 | a as u32 & 0x7FFF),
            _ => 0xA0_0000 | a as u32,
        }
    }

    // MARK: For debuggers

    /// The one address that everything repeated is known by.
    pub fn canonical(&self, a: u32) -> u32 {
        let a = a & 0xFF_FFFF;
        match a >> 16 {
            0xE0..=0xFF => 0xFF_0000 | a,
            0xA0 if a & 0xFFFF < 0x4000 => a & !0x2000,
            0xC0..=0xDF => 0xC0_0000 | a & 0x1F,
            _ => a,
        }
    }
    pub fn is_memory(&self, a: u32) -> bool {
        let a = a & 0xFF_FFFF;
        a >= 0xE0_0000 || self.is_rom(a) || self.save_offset(a).is_some()
    }
    pub fn is_rom(&self, a: u32) -> bool {
        a & 0xFF_FFFF < 0xA0_0000 && self.save_offset(a).is_none() && self.rom_offset(a).is_some()
    }

    /// What's at an address, without anything noticing.
    pub fn peek8(&self, a: u32) -> u8 {
        let a = a & 0xFF_FFFF;
        let half = |v: u16| if a & 1 != 0 { v as u8 } else { (v >> 8) as u8 };
        match a >> 16 {
            0..=0x9F => self.cart8(a),
            0xA0 => match a & 0xFFFF {
                z @ 0..=0x3FFF => self.zram[z as usize & 0x1FFF],
                0x4000..=0x5FFF => self.sound.peek_fm(self.now),
                _ => 0xFF,
            },
            0xA1 => match a & 0xFFFE {
                0..=0x1F => self.controller_read(a >> 1 & 15),
                0x1100 => half((!self.has_bus() as u16) << 8),
                _ => 0,
            },
            0xC0..=0xDF => match a & 0x1E {
                4 | 6 => half(self.vdp.peek_status(self.now)),
                8..=15 => half(self.vdp.count(self.now)),
                _ => 0,
            },
            0xE0.. => self.ram[a as usize & 0xFFFF],
            _ => 0,
        }
    }
    pub fn peek16(&self, a: u32) -> u16 {
        (self.peek8(a) as u16) << 8 | self.peek8(a.wrapping_add(1)) as u16
    }
    pub fn peek32(&self, a: u32) -> u32 {
        (self.peek16(a) as u32) << 16 | self.peek16(a.wrapping_add(2)) as u32
    }
    /// Puts a byte in memory. (Not in the ROM: that's `patch`.)
    pub fn poke8(&mut self, a: u32, v: u8) -> bool {
        let a = a & 0xFF_FFFF;
        match a >> 16 {
            0..=0x9F => match self.save_offset(a) {
                Some(i) => self.save[i] = v,
                None => return self.patch(a, v),
            },
            0xA0 if a & 0xFFFF < 0x4000 => self.zram[a as usize & 0x1FFF] = v,
            0xA0..=0xDF => {
                if a >> 16 == 0xA0 {
                    self.z_write(a as u16, v, self.now);
                } else {
                    self.write_io(a, v as u16 * 0x101, a & 1 == 0, a & 1 != 0);
                }
            }
            _ => self.ram[a as usize & 0xFFFF] = v,
        }
        true
    }
    /// Changes the ROM, for as long as the cartridge is in.
    pub fn patch(&mut self, a: u32, v: u8) -> bool {
        match self.rom_offset(a) {
            Some(i) => Arc::make_mut(&mut self.cart).rom[i] = v,
            None => return false,
        }
        true
    }

    /// Tells the debugger about an access to something it's watching. Writes come here before they happen.
    #[cold]
    fn watch(&mut self, a: u32, size: u8, v: u16, write: bool, who: Who) {
        let a = self.canonical(a);
        for n in 0..self.watches.len() {
            let w = &self.watches[n];
            if (if write { w.write } else { w.read }) && a < w.from + w.length && w.from < a + size as u32 {
                let was = if size == 1 { self.peek8(a) as u16 } else { self.peek16(a) };
                self.seen.push(Seen { id: w.id, address: a, size, was, value: v, write, who });
            }
        }
    }
}

impl cpu::Bus for Board {
    #[inline]
    fn read8(&mut self, a: u32) -> u8 {
        self.access();
        let a = a & 0xFF_FFFF;
        let v = match a >> 20 {
            0..=9 => self.cart8(a),
            0xE | 0xF => self.ram[a as usize & 0xFFFF],
            _ => {
                let v = self.read_io(a);
                if a & 1 != 0 { v as u8 } else { (v >> 8) as u8 }
            }
        };
        if !self.watches.is_empty() {
            self.watch(a, 1, v as u16, false, Who::Main);
        }
        v
    }
    #[inline]
    fn read16(&mut self, a: u32) -> u16 {
        self.access();
        let a = a & 0xFF_FFFF;
        let v = match a >> 20 {
            0..=9 => self.cart16(a),
            0xE | 0xF => self.ram16(a),
            _ => self.read_io(a),
        };
        if !self.watches.is_empty() {
            self.watch(a, 2, v, false, Who::Main);
        }
        v
    }
    #[inline]
    fn write8(&mut self, a: u32, v: u8) {
        self.access();
        let a = a & 0xFF_FFFF;
        if !self.watches.is_empty() {
            self.watch(a, 1, v as u16, true, Who::Main);
        }
        match a >> 20 {
            0xE | 0xF => self.ram[a as usize & 0xFFFF] = v,
            0..=9 => self.write_cart(a, v as u16 * 0x101, a & 1 == 0, a & 1 != 0),
            _ => self.write_io(a, v as u16 * 0x101, a & 1 == 0, a & 1 != 0),
        }
    }
    #[inline]
    fn write16(&mut self, a: u32, v: u16) {
        self.access();
        let a = a & 0xFF_FFFF;
        if !self.watches.is_empty() {
            self.watch(a, 2, v, true, Who::Main);
        }
        match a >> 20 {
            0xE | 0xF => {
                let i = a as usize & 0xFFFE;
                [self.ram[i], self.ram[i | 1]] = v.to_be_bytes();
            }
            0..=9 => self.write_cart(a, v, true, true),
            _ => self.write_io(a, v, true, true),
        }
    }
    #[inline]
    fn fetch(&mut self, a: u32, timed: bool) -> u16 {
        if !timed {
            return self.peek16(a);
        }
        self.access();
        let a = a & 0xFF_FFFF;
        let v = match a >> 20 {
            0..=9 => self.cart16(a),
            0xE | 0xF => self.ram16(a),
            _ => self.read_io(a),
        };
        self.open = v;
        v
    }
    #[inline]
    fn idle(&mut self, clocks: u32) {
        self.pass(clocks as u64);
    }
    #[inline(always)]
    fn ipl(&self) -> u8 {
        self.vdp.level()
    }
    fn acknowledge(&mut self, level: u8) -> u8 {
        self.vdp.acknowledge();
        24 + level
    }
    fn write_locked(&mut self, _: u32, _: u8) {
        // The bus doesn't hold still for it: the time goes by, and nothing's written.
        self.access();
    }
}

/// The Z80's end.
struct Lines<'a>(&'a mut Board);

impl Lines<'_> {
    #[inline(always)]
    fn seen(&mut self, a: u16, v: u8, write: bool) {
        if !self.0.watches.is_empty() {
            let at = self.0.from_z(a);
            self.0.watch(at, 1, v as u16, write, Who::Z80);
        }
    }
    /// The 68000's bus takes a while to get, and it goes without in the meantime.
    #[inline(always)]
    fn borrow(&mut self, a: u16) {
        if a >= 0x8000 {
            self.0.z_now += 3 * Z;
            self.0.owed += 11 * CPU;
        }
    }
}
impl z80::Bus for Lines<'_> {
    #[inline]
    fn fetch(&mut self, a: u16) -> u8 {
        self.0.z_now += 4 * Z;
        self.borrow(a);
        self.0.z_read(a, self.0.z_now)
    }
    #[inline]
    fn read(&mut self, a: u16) -> u8 {
        self.0.z_now += 3 * Z;
        self.borrow(a);
        let v = self.0.z_read(a, self.0.z_now);
        self.seen(a, v, false);
        v
    }
    #[inline]
    fn write(&mut self, a: u16, v: u8) {
        self.0.z_now += 3 * Z;
        self.borrow(a);
        self.seen(a, v, true);
        self.0.z_write(a, v, self.0.z_now);
    }
    fn input(&mut self, _: u16) -> u8 {
        self.0.z_now += 4 * Z;
        0xFF
    }
    fn output(&mut self, _: u16, _: u8) {
        self.0.z_now += 4 * Z;
    }
    fn acknowledge(&mut self) -> u8 {
        self.0.z_now += 7 * Z;
        0xFF
    }
    #[inline]
    fn idle(&mut self, t: u32) {
        self.0.z_now += t as u64 * Z;
    }
    #[inline]
    fn interrupting(&self) -> bool {
        self.0.z_now.wrapping_sub(self.0.z_interrupt) < LINE
    }
}

impl Sync for Board {
    fn sync(&mut self, s: &mut State) {
        s.bytes(&mut self.ram[..]);
        s.bytes(&mut self.zram[..]);
        s.bytes(&mut self.save);
        self.eeprom.sync(s);
        self.z80.sync(s);
        self.z_now.sync(s);
        self.bus_asked.sync(s);
        self.z_reset.sync(s);
        self.z_bank.sync(s);
        self.z_interrupt.sync(s);
        self.now.sync(s);
        self.refresh_at.sync(s);
        self.owed.sync(s);
        self.open.sync(s);
        self.banks.sync(s);
        self.save_on.sync(s);
        self.overseas.sync(s);
        self.ports.sync(s);
        self.vdp.sync(s);
        self.sound.sync(s);
    }
}
