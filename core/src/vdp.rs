//! The VDP (315-5313): the picture, video memory, DMA and the interrupts.
//!
//! It's never run a clock at a time. Whoever's about to change something it
//! would notice calls `run` first, which draws and copies up to that moment
//! with everything as it was; so what's changed in the middle of a line
//! shows from there on.

use crate::state::{State, Sync};

/// Master clocks in a line of the picture.
pub const LINE: u64 = 3420;
/// How far into a line the picture starts. (A line starts where the vertical counter goes up, at the end of the last one's picture.)
const LEFT: u64 = 860;
/// Where in the first line of the vertical blank its interrupt comes.
const VINT: u64 = 788;

pub const LAYERS: [&str; 4] = ["Plane A", "Plane B", "Window", "Sprites"];
pub const HIDE_A: u8 = 1;
pub const HIDE_B: u8 = 2;
pub const HIDE_WINDOW: u8 = 4;
pub const HIDE_SPRITES: u8 = 8;

/// What `Change::register` says when it wasn't a register.
pub const CRAM: u8 = 0x40;
pub const VSRAM: u8 = 0x41;
pub const VRAM: u8 = 0x42;

/// Something written that changes the picture, and when.
#[derive(Clone, Copy)]
pub struct Change {
    pub line: u16,
    pub dot: u16,
    pub register: u8,
    pub address: u16,
    pub value: u16,
    pub dma: bool,
}

pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Dma {
    #[default]
    None,
    /// From the 68000's memory, which has it stopped until it's done.
    Memory,
    Fill,
    Copy,
}

/// A DMA that's been started, for the debugger.
#[derive(Clone, Copy)]
pub struct Copied {
    pub line: u16,
    pub kind: Dma,
    pub from: u32,
    pub to: u16,
    pub target: u8,
    pub length: u32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Vram,
    Cram,
    Vsram,
    Nowhere,
}

/// When the next free access to video memory is, from each clock (halved) of a line:
/// for H32 and H40, with the picture on and with it off.
static SLOTS: [[[u16; 1710]; 2]; 2] = [[slots(&H32, 16), blank_slots(171, &[1290, 1930, 2570, 3210])], [slots(&H40, 18), blank_slots(210, &[1204, 1716, 2228, 2740, 3252])]];
const H32: [u16; 18] = [230, 510, 810, 970, 1130, 1450, 1610, 1770, 2090, 2250, 2410, 2730, 2890, 3050, 3350, 3370, 0, 0];
const H40: [u16; 18] = [352, 820, 948, 1076, 1332, 1460, 1588, 1844, 1972, 2100, 2356, 2484, 2612, 2868, 2996, 3124, 3364, 3380];

const fn slots(at: &[u16; 18], n: usize) -> [u16; 1710] {
    let mut out = [0; 1710];
    let (mut i, mut k) = (0, 0);
    while i < 1710 {
        while k < n && (at[k] as usize) < i * 2 {
            k += 1;
        }
        out[i] = if k < n { at[k] } else { LINE as u16 + at[0] };
        i += 1;
    }
    out
}
/// All of them, but for the few that keep the memory refreshed.
const fn blank_slots(n: usize, refresh: &[u16]) -> [u16; 1710] {
    let mut out = [0; 1710];
    let mut i = 0;
    while i < 1710 {
        let mut k = (i * 2 * n).div_ceil(LINE as usize);
        loop {
            let at = k * LINE as usize / n;
            let mut busy = false;
            let mut r = 0;
            while r < refresh.len() {
                let d = refresh[r] as isize - at as isize;
                busy = busy || d >= 0 && d < (LINE as usize / n) as isize;
                r += 1;
            }
            if !busy && at >= i * 2 {
                out[i] = at as u16;
                break;
            }
            k += 1;
        }
        i += 1;
    }
    out
}

#[derive(Clone)]
pub struct Vdp {
    pub vram: Box<[u8; 0x1_0000]>,
    pub cram: [u16; 64],
    pub vsram: [u16; 40],
    pub regs: [u8; 24],
    /// Its own copy of where sprites are and which comes next, kept as they're written.
    pub sat: [[u8; 4]; 80],

    // The control port.
    pub code: u8,
    pub address: u16,
    second: bool,
    /// Read ahead, for the data port.
    buffer: u16,
    ready: u64,
    /// The last word written.
    last: u16,
    /// When each of the last four words written is done with.
    fifo: [u64; 4],
    fifo_at: u8,
    /// Video memory's busy until then.
    free: u64,
    pub dma: Dma,
    /// A fill's waiting for what to fill with.
    armed: bool,
    dma_next: u64,

    pub pal: bool,
    pub line: u16,
    pub lines: u16,
    pub line_start: u64,
    /// When something next happens that a program could notice without looking.
    pub event: u64,
    counter: u8,
    pub hint: bool,
    pub vint: bool,
    /// The vertical interrupt's flag, in the status.
    happened: bool,
    over: bool,
    collided: bool,
    pub odd: bool,
    latched: Option<u16>,
    /// How much of the line's drawn, and whether what it needs has been fetched.
    drawn: u16,
    fetched: bool,
    scroll: [u16; 2],
    /// Sprites used up the last line's dots.
    spent: bool,

    pub frame_number: u64,
    pub frame_ready: bool,

    // What follows isn't the machine's.
    pub hidden: u8,
    pub log_changes: bool,
    pub changes: Vec<Change>,
    pub last_changes: Vec<Change>,
    /// The DMAs this frame, and last.
    pub copies: Vec<Copied>,
    pub last_copies: Vec<Copied>,
    pub dma_words: u64,
    in_dma: bool,
    sprites: [u8; 320],
    colours: [[u32; 64]; 3],
    row: [u32; 320],
    widths: Vec<u16>,
    work: Vec<u32>,
    pub frame: std::sync::Arc<Frame>,
}

impl Default for Frame {
    fn default() -> Self {
        Frame { width: 320, height: 224, pixels: vec![0xFF00_0000; 320 * 224] }
    }
}

/// The nine-bit colours as the machine's own video output has them: in shadow, plain, and highlighted.
const LEVELS: [[u8; 8]; 3] = [[0, 29, 52, 70, 87, 101, 116, 130], [0, 52, 87, 116, 144, 172, 206, 255], [130, 144, 158, 172, 187, 206, 228, 255]];
pub fn rgb(c: u16, light: usize) -> u32 {
    let l = &LEVELS[light];
    let v = |s: u16| l[(c >> s & 7) as usize] as u32;
    0xFF00_0000 | v(9) << 16 | v(5) << 8 | v(1)
}

impl Vdp {
    pub fn new(pal: bool) -> Vdp {
        let mut v = Vdp {
            vram: vec![0; 0x1_0000].into_boxed_slice().try_into().unwrap(), cram: [0; 64], vsram: [0; 40], regs: [0; 24], sat: [[0; 4]; 80],
            code: 0, address: 0, second: false, buffer: 0, ready: 0, last: 0, fifo: [0; 4], fifo_at: 0, free: 0, dma: Dma::None, armed: false, dma_next: 0,
            pal, line: 0, lines: 0, line_start: 0, event: LINE, counter: 0, hint: false, vint: false, happened: false, over: false, collided: false, odd: false, latched: None, drawn: 0, fetched: false, scroll: [0; 2], spent: false,
            frame_number: 0, frame_ready: false, hidden: 0, log_changes: false, changes: vec![], last_changes: vec![], copies: vec![], last_copies: vec![], dma_words: 0, in_dma: false,
            sprites: [0; 320], colours: [[0; 64]; 3], row: [0; 320], widths: vec![320; 480], work: vec![0xFF00_0000; 320 * 480], frame: Default::default(),
        };
        v.lines = v.total();
        v.recolour();
        v
    }
    fn recolour(&mut self) {
        for light in 0..3 {
            for i in 0..64 {
                self.colours[light][i] = rgb(self.cram[i], light);
            }
        }
    }

    // MARK: What the registers say

    pub fn h40(&self) -> bool {
        self.regs[12] & 1 != 0
    }
    pub fn width(&self) -> u16 {
        if self.h40() { 320 } else { 256 }
    }
    pub fn height(&self) -> u16 {
        if self.regs[1] & 8 != 0 { 240 } else { 224 }
    }
    fn total(&self) -> u16 {
        // (Interlaced, every other field's a line longer.)
        (if self.pal { 312 } else { 262 }) + (if self.interlaced() { self.odd } else { self.pal }) as u16
    }
    pub fn interlaced(&self) -> bool {
        self.regs[12] & 2 != 0
    }
    /// Interlaced, with twice the lines.
    pub fn double(&self) -> bool {
        self.regs[12] & 6 == 6
    }
    pub fn mode5(&self) -> bool {
        self.regs[1] & 4 != 0
    }
    pub fn display(&self) -> bool {
        self.regs[1] & 0x40 != 0
    }
    pub fn vblank(&self) -> bool {
        self.line >= self.height() && self.line != self.lines - 1
    }
    pub fn shadows(&self) -> bool {
        self.regs[12] & 8 != 0
    }
    pub fn plane_address(&self, plane: usize) -> usize {
        if plane == 0 { (self.regs[2] as usize & 0x38) << 10 } else { (self.regs[4] as usize & 7) << 13 }
    }
    pub fn window_address(&self) -> usize {
        (self.regs[3] as usize & if self.h40() { 0x3C } else { 0x3E }) << 10
    }
    pub fn sprites_address(&self) -> usize {
        (self.regs[5] as usize & if self.h40() { 0x7E } else { 0x7F }) << 9
    }
    pub fn scroll_address(&self) -> usize {
        (self.regs[13] as usize & 0x3F) << 10
    }
    /// The planes' size in tiles. (There's only ever room for 4096.)
    pub fn plane_size(&self) -> (usize, usize) {
        let h = match self.regs[16] >> 4 & 3 { 0 => 32, 1 => 64, _ => 128 };
        match self.regs[16] & 3 {
            0 => (32, h),
            1 => (64, h.min(64)),
            2 => (32, 1),
            _ => (128, 32),
        }
    }
    pub fn sprite_limit(&self) -> usize {
        if self.h40() { 80 } else { 64 }
    }
    pub fn word(&self, a: usize) -> u16 {
        (self.vram[a & 0xFFFE] as u16) << 8 | self.vram[a & 0xFFFE | 1] as u16
    }
    pub fn dma_length(&self) -> u32 {
        match self.regs[19] as u32 | (self.regs[20] as u32) << 8 {
            0 => 0x1_0000,
            n => n,
        }
    }
    pub fn dma_source(&self) -> u32 {
        (self.regs[21] as u32 | (self.regs[22] as u32) << 8 | (self.regs[23] as u32 & 0x7F) << 16) << 1
    }
    pub fn target(&self) -> Target {
        match self.code & 15 {
            0 | 1 => Target::Vram,
            3 | 8 => Target::Cram,
            4 | 5 => Target::Vsram,
            _ => Target::Nowhere,
        }
    }

    // MARK: Time

    /// How far along the picture is, in dots.
    fn dots(&self, now: u64) -> u16 {
        let c = now.saturating_sub(self.line_start + LEFT);
        (c / if self.h40() { 8 } else { 10 }).min(self.width() as u64) as u16
    }
    /// The same for a debugger, which can be in the margin.
    pub fn dot(&self, now: u64) -> u16 {
        self.dots(now)
    }

    /// The first free access to video memory from then on.
    #[inline]
    fn slot(&self, t: u64) -> u64 {
        let t = t.max(self.line_start) + 1 & !1;
        let c = (t - self.line_start) % LINE;
        let blank = self.vblank() || !self.display();
        t - c + SLOTS[self.h40() as usize][blank as usize][c as usize / 2] as u64
    }

    /// Everything up to now, in order.
    pub fn run(&mut self, now: u64) {
        loop {
            let end = self.line_start + LINE;
            let to = now.min(end);
            while matches!(self.dma, Dma::Fill | Dma::Copy) && self.dma_next <= to {
                self.copy_one();
            }
            if self.line == self.height() && self.event == self.line_start + VINT && to >= self.event {
                self.happened = true;
                self.vint = true;
                self.event = end;
            }
            if now < end {
                return;
            }
            self.draw(end);
            self.finish_line();
        }
    }

    fn finish_line(&mut self) {
        let height = self.height();
        if self.line < height {
            self.keep_row();
        }
        self.line_start += LINE;
        self.line += 1;
        if self.line >= self.lines {
            self.line = 0;
            self.odd = self.interlaced() && !self.odd;
            self.lines = self.total();
        }
        self.event = self.line_start + LINE;
        (self.drawn, self.fetched) = (0, false);
        if self.line == height {
            self.event = self.line_start + VINT;
            self.finish_frame();
        }
        if self.line == 0 || self.line > height {
            self.counter = self.regs[10];
        } else if self.counter == 0 {
            self.counter = self.regs[10];
            self.hint = true;
        } else {
            self.counter -= 1;
        }
    }

    fn keep_row(&mut self) {
        let y = if self.double() { self.line as usize * 2 + self.odd as usize } else { self.line as usize };
        self.widths[y] = self.width();
        self.work[y * 320..][..320].copy_from_slice(&self.row);
    }

    fn finish_frame(&mut self) {
        self.frame_number += 1;
        self.frame_ready = true;
        self.last_copies = std::mem::take(&mut self.copies);
        self.last_changes = std::mem::take(&mut self.changes);
        self.show();
    }
    /// The picture as it is so far, with what's left of the last one below it.
    pub fn compose(&mut self, now: u64) {
        self.run(now);
        self.draw(now);
        if self.line < self.height() {
            let y = if self.double() { self.line as usize * 2 + self.odd as usize } else { self.line as usize };
            let to = self.drawn as usize;
            self.work[y * 320..][..to].copy_from_slice(&self.row[..to]);
        }
        self.show();
    }
    fn show(&mut self) {
        let height = self.height() as usize * if self.double() { 2 } else { 1 };
        let width = if self.widths[..height].contains(&320) { 320 } else { 256 };
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            let row = &self.work[y * 320..][..320];
            if width == 256 || self.widths[y] == 320 {
                pixels.extend_from_slice(&row[..width]);
            } else {
                pixels.extend((0..320).map(|x| row[x * 4 / 5]));
            }
        }
        self.frame = std::sync::Arc::new(Frame { width, height, pixels });
    }

    /// The level of interrupt it's asking for.
    #[inline(always)]
    pub fn level(&self) -> u8 {
        if self.vint && self.regs[1] & 0x20 != 0 {
            6
        } else if self.hint && self.regs[0] & 0x10 != 0 {
            4
        } else {
            0
        }
    }
    pub fn acknowledge(&mut self) {
        if self.vint && self.regs[1] & 0x20 != 0 {
            (self.vint, self.happened) = (false, false);
        } else {
            self.hint = false;
        }
    }

    // MARK: Its ports

    pub fn status(&mut self, now: u64) -> u16 {
        self.run(now);
        self.second = false;
        let v = self.peek_status(now);
        (self.over, self.collided) = (false, false);
        v
    }
    pub fn peek_status(&self, now: u64) -> u16 {
        let c = now.saturating_sub(self.line_start);
        let hblank = if self.h40() { (224..868).contains(&c) } else { (280..860).contains(&c) };
        let waiting = self.fifo.iter().filter(|t| **t > now).count();
        0x3400 | ((waiting == 0) as u16) << 9 | ((waiting == 4) as u16) << 8 | (self.happened as u16) << 7 | (self.over as u16) << 6 | (self.collided as u16) << 5
            | (self.odd as u16) << 4 | ((self.vblank() || !self.display()) as u16) << 3 | (hblank as u16) << 2 | ((self.dma != Dma::None) as u16) << 1 | self.pal as u16
    }

    pub fn counters(&mut self, now: u64) -> u16 {
        self.run(now);
        self.latched.unwrap_or_else(|| self.count(now))
    }
    pub fn count(&self, now: u64) -> u16 {
        let c = now.saturating_sub(self.line_start).min(LINE - 1);
        let h = if self.h40() {
            let d = c * 420 / LINE;
            if d < 35 { 0x14A + d } else { 0x1C9 + d - 35 }
        } else {
            let d = c / 10;
            if d < 30 { 0x10A + d } else { 0x1D2 + d - 30 }
        };
        let v = self.line;
        let jump = match (self.pal, self.height()) {
            (false, 224) => 0xEB,
            (false, _) => 0x106,
            (true, 224) => 0x103,
            (true, _) => 0x10B,
        };
        let v = if v < jump { v } else { 0x200u16.wrapping_sub(self.lines - v) };
        let v = if self.double() { v << 1 & 0xFE | v >> 7 & 1 } else if self.interlaced() { v & 0xFE | v >> 8 & 1 } else { v & 0xFF };
        v << 8 | (h >> 1 & 0xFF) as u16
    }

    fn note(&mut self, now: u64, register: u8, address: u16, value: u16) {
        if self.log_changes && self.changes.len() < 100_000 {
            self.changes.push(Change { line: self.line, dot: self.dots(now), register, address, value, dma: self.in_dma });
        }
    }

    pub fn write_control(&mut self, now: u64, v: u16) {
        self.run(now);
        if self.second {
            self.second = false;
            self.code = self.code & 3 | (v >> 2 & 0x3C) as u8;
            self.address = self.address & 0x3FFF | v << 14;
        } else if v & 0xC000 == 0x8000 {
            self.write_register(now, (v >> 8 & 0x1F) as usize, v as u8);
            self.code &= 0x3C;
            return;
        } else {
            self.second = true;
            self.code = self.code & 0x3C | (v >> 14) as u8;
            self.address = self.address & 0xC000 | v & 0x3FFF;
            return;
        }
        if self.code & 0x20 != 0 && self.regs[1] & 0x10 != 0 {
            match self.regs[23] >> 6 {
                0 | 1 => self.start(Dma::Memory, now),
                2 => self.armed = true,
                _ => self.start(Dma::Copy, now),
            }
        } else if self.code & 1 == 0 {
            self.read_ahead(now);
        }
    }

    fn start(&mut self, kind: Dma, now: u64) {
        self.dma = kind;
        self.armed = false;
        self.dma_next = self.slot(now.max(self.free));
        if self.copies.len() < 1000 {
            let target = match self.target() {
                Target::Cram => CRAM,
                Target::Vsram => VSRAM,
                _ => VRAM,
            };
            self.copies.push(Copied { line: self.line, kind, from: self.dma_source(), to: self.address, target, length: self.dma_length() });
        }
    }

    pub fn write_register(&mut self, now: u64, r: usize, v: u8) {
        if r >= 24 || r > 10 && !self.mode5() {
            return;
        }
        self.draw(now);
        self.note(now, r as u8, 0, v as u16);
        let was = std::mem::replace(&mut self.regs[r], v);
        if r == 0 && (was ^ v) & 2 != 0 {
            self.latched = (v & 2 != 0).then(|| self.count(now));
        }
    }

    fn read_ahead(&mut self, now: u64) {
        let a = self.address;
        // (What isn't there is whatever was last written.)
        self.buffer = match self.code & 15 {
            0 => self.word(a as usize),
            8 => self.cram[a as usize >> 1 & 63] | self.last & !0x0EEE,
            4 => self.vsram.get(a as usize >> 1 & 63).copied().unwrap_or(self.vsram[0]) | self.last & !0x07FF,
            12 => self.vram[a as usize ^ 1] as u16 | self.last & 0xFF00,
            _ => self.last,
        };
        self.address = a.wrapping_add(self.regs[15] as u16);
        self.free = self.slot(now.max(self.free)) + 1;
        if self.code & 15 == 0 {
            self.free = self.slot(self.free) + 1;
        }
        self.ready = self.free;
    }

    /// What's been read, and when.
    pub fn read_data(&mut self, now: u64) -> (u16, u64) {
        self.run(now);
        self.second = false;
        if self.code & 1 != 0 {
            return (self.last, now);
        }
        let (v, at) = (self.buffer, now.max(self.ready));
        self.read_ahead(at);
        (v, at)
    }

    /// Returns when the 68000 can get on.
    pub fn write_data(&mut self, now: u64, v: u16) -> u64 {
        self.run(now);
        self.second = false;
        let i = self.fifo_at as usize & 3;
        let at = now.max(self.fifo[i]);
        self.run(at);
        let target = self.target();
        let start = self.slot(at.max(self.free));
        self.free = if target == Target::Vram { self.slot(start + 1) + 1 } else { start + 1 };
        self.fifo[i] = self.free;
        self.fifo_at = self.fifo_at.wrapping_add(1);
        self.put(at, v);
        if self.armed {
            self.start(Dma::Fill, at);
        }
        at
    }

    /// A word to wherever it's set to go, and on to the next.
    fn put(&mut self, now: u64, v: u16) {
        let a = self.address;
        match self.target() {
            Target::Vram if self.code & 1 != 0 => {
                let v = if a & 1 != 0 { v.swap_bytes() } else { v };
                self.note(now, VRAM, a, v);
                self.set_vram(now, a & !1, (v >> 8) as u8);
                self.set_vram(now, a | 1, v as u8);
            }
            Target::Cram if self.code & 1 != 0 => {
                self.note(now, CRAM, a >> 1 & 63, v);
                self.set_cram(now, a as usize >> 1 & 63, v);
            }
            Target::Vsram if self.code & 1 != 0 => {
                let i = a as usize >> 1 & 63;
                if i < 40 {
                    self.note(now, VSRAM, i as u16, v);
                    self.draw(now);
                    self.vsram[i] = v & 0x7FF;
                }
            }
            _ => {}
        }
        self.last = v;
        self.address = a.wrapping_add(self.regs[15] as u16);
    }
    fn set_vram(&mut self, now: u64, a: u16, v: u8) {
        let a = a as usize;
        if self.vram[a] != v {
            self.draw(now);
            self.vram[a] = v;
        }
        let i = a.wrapping_sub(self.sprites_address());
        if i < self.sprite_limit() * 8 && i & 4 == 0 {
            self.sat[i / 8][i & 3] = v;
        }
    }
    pub fn set_cram(&mut self, now: u64, i: usize, v: u16) {
        let v = v & 0xEEE;
        if self.cram[i] != v {
            self.draw(now);
            self.cram[i] = v;
            for light in 0..3 {
                self.colours[light][i] = rgb(v, light);
            }
        }
    }
    /// For debuggers: memory as if it had always been that way.
    pub fn poke(&mut self, a: usize, v: u8) {
        let i = a.wrapping_sub(self.sprites_address());
        self.vram[a] = v;
        if i < self.sprite_limit() * 8 && i & 4 == 0 {
            self.sat[i / 8][i & 3] = v;
        }
    }

    // MARK: DMA

    /// When the next word from the 68000's memory is wanted.
    pub fn wants(&self) -> u64 {
        self.dma_next
    }
    pub fn give(&mut self, now: u64, v: u16) {
        self.run(now);
        self.in_dma = true;
        self.put(now, v);
        self.in_dma = false;
        self.free = if self.target() == Target::Vram { self.slot(now + 1) + 1 } else { now + 1 };
        self.dma_next = self.slot(self.free);
        // (It can't cross into another 128K.)
        self.count_down(1);
    }
    fn count_down(&mut self, step: u16) {
        self.dma_words += 1;
        let source = (self.regs[21] as u16 | (self.regs[22] as u16) << 8).wrapping_add(step);
        [self.regs[21], self.regs[22]] = source.to_le_bytes();
        let left = (self.regs[19] as u16 | (self.regs[20] as u16) << 8).wrapping_sub(1);
        [self.regs[19], self.regs[20]] = left.to_le_bytes();
        if left == 0 {
            self.dma = Dma::None;
        }
    }
    fn copy_one(&mut self) {
        let now = self.dma_next;
        self.in_dma = true;
        let a = self.address;
        if self.dma == Dma::Copy {
            let v = self.vram[(self.regs[21] as usize | (self.regs[22] as usize) << 8) ^ 1];
            self.set_vram(now, a ^ 1, v);
            self.address = a.wrapping_add(self.regs[15] as u16);
            self.free = self.slot(now + 1) + 1;
        } else {
            if self.target() == Target::Vram {
                self.set_vram(now, a ^ 1, (self.last >> 8) as u8);
                self.address = a.wrapping_add(self.regs[15] as u16);
            } else {
                self.put(now, self.last);
            }
            self.free = now + 1;
        }
        self.in_dma = false;
        self.dma_next = self.slot(self.free);
        self.count_down(1);
    }

    // MARK: Drawing

    /// Draws the line as far as it's got.
    fn draw(&mut self, now: u64) {
        if self.line >= self.height() {
            return;
        }
        let to = self.dots(now);
        if to <= self.drawn {
            return;
        }
        if !self.fetched {
            self.fetched = true;
            self.fetch_scroll();
            self.fetch_sprites();
        }
        let (from, to) = (self.drawn as usize, to as usize);
        self.drawn = to as u16;
        let back = self.regs[7] as usize & 63;
        if !self.display() || !self.mode5() {
            self.row[from..to].fill(self.colours[1][back]);
            return;
        }
        let (mut a, mut b) = ([0u8; 320], [0u8; 320]);
        self.plane(1, from, to, &mut b);
        self.plane_a(from, to, &mut a);
        if self.shadows() {
            for x in from..to {
                self.row[x] = self.shaded(a[x], b[x], self.sprites[x], back);
            }
        } else {
            let colours = &self.colours[1];
            for x in from..to {
                self.row[x] = colours[top(a[x], b[x], self.sprites[x], back)];
            }
        }
        if self.regs[0] & 0x20 != 0 && from < 8 {
            self.row[from..to.min(8)].fill(self.colours[1][back]);
        }
    }

    fn shaded(&self, a: u8, b: u8, s: u8, back: usize) -> u32 {
        let lit = ((a | b) >> 7) as usize;
        if s & 15 != 0 && (s & 0x80 != 0 || !(a & 0x80 != 0 && a & 15 != 0 || b & 0x80 != 0 && b & 15 != 0)) {
            return match s & 63 {
                // The two that shade what's behind them instead of covering it.
                62 => self.colours[lit + 1][top(a, b, 0, back)],
                63 => self.colours[0][top(a, b, 0, back)],
                c => self.colours[if s & 0x80 != 0 || c & 15 == 14 { 1 } else { lit }][c as usize],
            };
        }
        self.colours[lit][top(a, b, 0, back)]
    }

    fn fetch_scroll(&mut self) {
        let y = self.line as usize;
        let y = match self.regs[11] & 3 {
            0 => 0,
            1 => y & 7,
            2 => y & !7,
            _ => y,
        };
        let at = self.scroll_address() + (y & 0xFF) * 4;
        self.scroll = [self.word(at) & 0x3FF, self.word(at + 2) & 0x3FF];
    }

    /// The window takes plane A's place on some of the screen.
    fn plane_a(&self, from: usize, to: usize, out: &mut [u8; 320]) {
        let y = self.line as usize / 8;
        let edge = self.regs[18] as usize & 31;
        let whole = if self.regs[18] & 0x80 != 0 { y >= edge } else { y < edge };
        let at = ((self.regs[17] as usize & 31) * 16).min(320);
        let (left, right) = if whole { (0, 320) } else if self.regs[17] & 0x80 != 0 { (at, 320) } else { (0, at) };
        let (l, r) = (left.clamp(from, to), right.clamp(from, to));
        if l < r {
            self.window(l, r, out);
            if from < l {
                self.plane(0, from, l, out);
            }
            if r < to {
                self.plane(0, r, to, out);
            }
        } else {
            self.plane(0, from, to, out);
        }
    }

    /// A tile's row, eight dots as one number, the leftmost at the top.
    #[inline(always)]
    fn tile(&self, name: u16, y: usize) -> u32 {
        let a = if self.double() {
            (name as usize & 0x3FF) << 6 | (if name & 0x1000 != 0 { 15 - (y & 15) } else { y & 15 }) << 2
        } else {
            (name as usize & 0x7FF) << 5 | (if name & 0x1000 != 0 { 7 - (y & 7) } else { y & 7 }) << 2
        };
        let v = u32::from_be_bytes(self.vram[a..a + 4].try_into().unwrap());
        if name & 0x800 != 0 { flip(v) } else { v }
    }

    fn y(&self) -> (usize, u32) {
        if self.double() { (self.line as usize * 2 + self.odd as usize, 4) } else { (self.line as usize, 3) }
    }

    fn window(&self, from: usize, to: usize, out: &mut [u8; 320]) {
        if self.hidden & HIDE_WINDOW != 0 {
            return;
        }
        let (y, shift) = self.y();
        let row = self.window_address() + (y >> shift) * if self.h40() { 128 } else { 64 };
        let mut x = from;
        while x < to {
            let name = self.word(row + x / 8 * 2);
            let end = (x / 8 * 8 + 8).min(to);
            dots(&mut out[x..end], self.tile(name, y) << (x & 7) * 4, name);
            x = end;
        }
    }

    fn plane(&self, plane: usize, from: usize, to: usize, out: &mut [u8; 320]) {
        if self.hidden & (HIDE_A << plane) != 0 {
            return;
        }
        let (base, (wide, high)) = (self.plane_address(plane), self.plane_size());
        let scroll = self.scroll[plane] as usize;
        let (y, shift) = self.y();
        let columns = self.regs[11] & 4 != 0;
        let fine = scroll & 15;
        let mut x = from;
        while x < to {
            // (Scrolled part of the way across a column, there's a bit of one on the left that has no scroll of its own.)
            let v = if !columns {
                self.vsram[plane]
            } else if x < fine {
                if self.h40() { self.vsram[38] & self.vsram[39] } else { 0 }
            } else {
                self.vsram[((x - fine) / 16 * 2 + plane) % 40]
            } as usize;
            let py = y + v;
            let px = x.wrapping_sub(scroll);
            let at = base + ((py >> shift & (high - 1)) * wide + (px / 8 & (wide - 1))) * 2;
            let name = self.word(at);
            let end = (x + 8 - (px & 7)).min(to);
            dots(&mut out[x..end], self.tile(name, py) << (px & 7) * 4, name);
            x = end;
        }
    }

    /// The sprites on this line, which the machine fetches just before it.
    fn fetch_sprites(&mut self) {
        self.sprites.fill(0);
        if !self.display() || !self.mode5() {
            return;
        }
        let (y, _) = self.y();
        let double = self.double() as usize;
        let y = y + (128 << double);
        let table = self.sprites_address();
        let (most, width) = (self.width() as usize / 16, self.width() as usize);
        let limit = self.sprite_limit();
        let mut found = [(0u8, 0usize); 20];
        let mut count = 0;
        let mut n = 0;
        for _ in 0..limit {
            let s = self.sat[n];
            let top = ((s[0] as usize) << 8 | s[1] as usize) & (0x1FF << double | double);
            let row = y.wrapping_sub(top);
            if row < (s[2] as usize & 3) * (8 << double) + (8 << double) {
                if count == most {
                    self.over = true;
                    break;
                }
                found[count] = (n as u8, row);
                count += 1;
            }
            n = s[3] as usize & 0x7F;
            if n == 0 || n >= limit {
                break;
            }
        }
        let show = self.hidden & HIDE_SPRITES == 0;
        let mut left = width;
        let (mut masked, mut seen) = (false, self.spent);
        self.spent = false;
        for &(n, row) in &found[..count] {
            let at = table + n as usize * 8;
            let (name, x) = (self.word(at + 4), self.word(at + 6) as usize & 0x1FF);
            let size = self.sat[n as usize][2] as usize;
            let (w, h) = ((size >> 2 & 3) + 1, (size & 3) + 1);
            if x == 0 {
                // One off the left hides the ones after it, if there's been one that isn't.
                masked |= seen;
            } else {
                seen = true;
            }
            let tall = h * (8 << double);
            let row = if name & 0x1000 != 0 { tall - 1 - row } else { row };
            let dots = name >> 8 & 0x80 | name >> 9 & 0x30;
            for i in 0..w {
                if left == 0 {
                    self.spent = true;
                    return;
                }
                left -= 8;
                if masked {
                    continue;
                }
                let column = if name & 0x800 != 0 { w - 1 - i } else { i };
                let tile = name & 0x7FF;
                let v = self.tile(tile + (column * h + (row >> 3 + double)) as u16 & 0x7FF | name & 0x800, row);
                for k in 0..8 {
                    let c = (v >> (28 - k * 4) & 15) as u8;
                    let sx = (x + i * 8 + k) as usize;
                    if c == 0 || sx < 128 || sx >= 128 + width {
                        continue;
                    }
                    let d = &mut self.sprites[sx - 128];
                    if *d & 15 != 0 {
                        self.collided = true;
                    } else if show {
                        *d = dots as u8 | c;
                    }
                }
            }
        }
    }

    /// Where a sprite is, how big, and its tile and attributes.
    pub fn sprite(&self, n: usize) -> (i32, i32, usize, usize, u16) {
        let s = self.sat[n];
        let at = self.sprites_address() + n * 8;
        let double = self.double();
        let y = ((s[0] as i32) << 8 | s[1] as i32) & if double { 0x3FF } else { 0x1FF };
        ((self.word(at + 6) & 0x1FF) as i32 - 128, y - if double { 256 } else { 128 }, (s[2] as usize >> 2 & 3) + 1, (s[2] as usize & 3) + 1, self.word(at + 4))
    }
}

/// Which colour shows: a layer's dot has its priority at the top, then its palette, then its colour.
#[inline(always)]
fn top(a: u8, b: u8, s: u8, back: usize) -> usize {
    let on = |v: u8| v & 15 != 0;
    let high = |v: u8| v & 0x80 != 0 && on(v);
    let v = if high(s) {
        s
    } else if high(a) {
        a
    } else if high(b) {
        b
    } else if on(s) {
        s
    } else if on(a) {
        a
    } else if on(b) {
        b
    } else {
        return back;
    };
    v as usize & 63
}
/// A tile's dots, with the priority and palette in its name.
#[inline(always)]
fn dots(out: &mut [u8], mut v: u32, name: u16) {
    let with = (name >> 8 & 0x80 | name >> 9 & 0x30) as u8;
    for o in out {
        *o = with | (v >> 28) as u8;
        v <<= 4;
    }
}
fn flip(v: u32) -> u32 {
    let v = v.swap_bytes();
    v >> 4 & 0x0F0F_0F0F | (v & 0x0F0F_0F0F) << 4
}

impl Sync for Vdp {
    fn sync(&mut self, s: &mut State) {
        s.bytes(&mut self.vram[..]);
        self.cram.sync(s);
        self.vsram.sync(s);
        self.regs.sync(s);
        self.sat.sync(s);
        self.code.sync(s);
        self.address.sync(s);
        self.second.sync(s);
        self.buffer.sync(s);
        self.ready.sync(s);
        self.last.sync(s);
        self.fifo.sync(s);
        self.fifo_at.sync(s);
        self.free.sync(s);
        let mut dma = self.dma as u8;
        dma.sync(s);
        self.dma = [Dma::None, Dma::Memory, Dma::Fill, Dma::Copy][dma as usize & 3];
        self.armed.sync(s);
        self.dma_next.sync(s);
        self.pal.sync(s);
        self.line.sync(s);
        self.lines.sync(s);
        self.line_start.sync(s);
        self.event.sync(s);
        self.counter.sync(s);
        self.hint.sync(s);
        self.vint.sync(s);
        self.happened.sync(s);
        self.over.sync(s);
        self.collided.sync(s);
        self.odd.sync(s);
        self.latched.sync(s);
        self.drawn.sync(s);
        self.fetched.sync(s);
        self.scroll.sync(s);
        self.spent.sync(s);
        s.bytes(&mut self.sprites);
        self.frame_number.sync(s);
        self.frame_ready.sync(s);
        if s.loading() {
            if self.line >= 400 || self.lines == 0 || self.lines > 400 || self.drawn > 320 {
                s.fail();
                (self.line, self.lines, self.drawn) = (0, self.total(), 0);
            }
            self.recolour();
        }
    }
}
