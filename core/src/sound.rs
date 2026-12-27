//! The other sound chip, an SN76489 inside the VDP; and both of them mixed.

use crate::state::{State, Sync};
use crate::sync_fields;
use crate::ym2612::Ym2612;
use std::sync::OnceLock;

/// Samples a second, as heard.
pub const RATE: u64 = 48_000;
/// Master clocks in one of the FM chip's samples, and in one of the PSG's steps.
const FM: u64 = 1008;
const STEP: u64 = 240;
/// Its master clocks and Z80 clocks as `busy` counts them: how long it's busy after a write.
const BUSY: u64 = 32 * 42;

pub const VOICES: [&str; 11] = ["FM 1", "FM 2", "FM 3", "FM 4", "FM 5", "FM 6", "DAC", "PSG 1", "PSG 2", "PSG 3", "Noise"];

#[derive(Clone)]
pub struct Psg {
    pub periods: [u16; 3],
    pub noise: u8,
    /// 15 is silent.
    pub quiet: [u8; 4],
    counters: [u16; 4],
    high: [bool; 4],
    pub shift: u16,
    latch: u8,
}
sync_fields!(Psg { periods, noise, quiet, counters, high, shift, latch });

/// Two decibels a step.
const LOUD: [i32; 16] = [1000, 794, 631, 501, 398, 316, 251, 200, 158, 126, 100, 79, 63, 50, 40, 0];

impl Default for Psg {
    fn default() -> Self {
        Psg { periods: [0; 3], noise: 0, quiet: [15; 4], counters: [0; 4], high: [false; 4], shift: 0x8000, latch: 0 }
    }
}

impl Psg {
    pub fn write(&mut self, v: u8) {
        if v & 0x80 != 0 {
            self.latch = v >> 4 & 7;
        }
        let i = (self.latch >> 1) as usize;
        if self.latch & 1 != 0 {
            self.quiet[i] = v & 15;
        } else if i == 3 {
            self.noise = v & 7;
            self.shift = 0x8000;
        } else if v & 0x80 != 0 {
            self.periods[i] = self.periods[i] & 0x3F0 | v as u16 & 15;
        } else {
            self.periods[i] = self.periods[i] & 15 | (v as u16 & 0x3F) << 4;
        }
    }

    /// Sixteen of the Z80's clocks.
    fn step(&mut self) {
        for i in 0..3 {
            self.counters[i] = self.counters[i].saturating_sub(1);
            if self.counters[i] == 0 {
                self.counters[i] = self.periods[i];
                // (Too fast to hear, it's just on. Programs play samples that way.)
                self.high[i] = self.periods[i] < 2 || !self.high[i];
            }
        }
        self.counters[3] = self.counters[3].saturating_sub(1);
        if self.counters[3] == 0 {
            self.counters[3] = match self.noise & 3 { 3 => self.periods[2].max(1), n => 0x10 << n };
            self.high[3] = !self.high[3];
            if self.high[3] {
                let into = if self.noise & 4 != 0 { (self.shift ^ self.shift >> 3) & 1 } else { self.shift & 1 };
                self.shift = self.shift >> 1 | into << 15;
            }
        }
    }
    fn level(&self, muted: u16) -> i32 {
        (0..4).filter(|i| muted >> (7 + i) & 1 == 0 && if *i == 3 { self.shift & 1 != 0 } else { self.high[*i] }).map(|i| LOUD[self.quiet[i] as usize]).sum()
    }
    /// What a voice plays, in hertz.
    pub fn hz(&self, i: usize, master: f64) -> f64 {
        let n = if i < 3 { self.periods[i] } else { match self.noise & 3 { 3 => self.periods[2], n => 0x10 << n } };
        master / 15.0 / 32.0 / n.max(1) as f64 / if i == 3 { 16.0 } else { 1.0 }
    }
}

const TAPS: usize = 24;
const PHASES: usize = 128;
type Filter = [[i32; TAPS]; PHASES];

/// A short filter for each place between two samples, to go from the FM chip's rate to ours without what's too high for it folding back.
fn filter() -> &'static Filter {
    static F: OnceLock<Box<Filter>> = OnceLock::new();
    F.get_or_init(|| {
        let mut f = Box::new([[0; TAPS]; PHASES]);
        for (p, row) in f.iter_mut().enumerate() {
            let at = |i: usize| i as f64 - (TAPS / 2 - 1) as f64 - p as f64 / PHASES as f64;
            let one = |i: usize| {
                let x = at(i);
                let cut = 0.82;
                let s = if x.abs() < 1e-9 { cut } else { (std::f64::consts::PI * x * cut).sin() / (std::f64::consts::PI * x) };
                let w = std::f64::consts::PI * x / (TAPS as f64 / 2.0);
                s * (0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos())
            };
            let total: f64 = (0..TAPS).map(one).sum();
            for (i, v) in row.iter_mut().enumerate() {
                *v = (one(i) / total * 32768.0).round() as i32;
            }
        }
        f
    })
}

#[derive(Clone)]
pub struct Sound {
    pub fm: Ym2612,
    pub psg: Psg,
    hz: u64,
    /// When the next sample is, and the next of the PSG's steps.
    next: u64,
    step: u64,
    recent: [(i32, i32); TAPS],
    at: u8,
    between: u64,
    /// What's left after taking out how far from the middle it all sits.
    held: (i64, i64),

    // Not the machine's.
    pub muted: u16,
    /// Stereo, at `RATE`.
    pub output: Vec<i16>,
}

impl Sound {
    pub fn new(hz: u64) -> Sound {
        Sound { fm: Ym2612::default(), psg: Psg::default(), hz, next: FM, step: STEP, recent: [(0, 0); TAPS], at: 0, between: 0, held: (0, 0), muted: 0, output: vec![] }
    }

    /// Plays everything up to a moment.
    pub fn run(&mut self, now: u64) {
        while self.next <= now {
            let (from, to) = (self.next - FM, self.next);
            // The PSG's averaged over the sample.
            let mut sum = 0;
            let mut t = from;
            while t < to {
                let end = self.step.min(to);
                sum += self.psg.level(self.muted) as i64 * (end - t) as i64;
                t = end;
                if self.step == end {
                    self.psg.step();
                    self.step += STEP;
                }
            }
            let psg = (sum / FM as i64) as i32;
            self.fm.sample();
            let (l, r) = self.fm.mix(self.muted);
            // (About as loud as each is on the machine itself.)
            let i = self.at as usize;
            self.recent[i] = (l * 18 + psg * 12 / 5, r * 18 + psg * 12 / 5);
            self.at = ((i + 1) % TAPS) as u8;
            self.next += FM;
            self.between += RATE * FM;
            if self.between >= self.hz {
                self.between -= self.hz;
                self.put();
            }
        }
    }

    fn put(&mut self) {
        // (How long ago it was, as part of a sample: so how far on from the one before last.)
        let late = (self.between * PHASES as u64 / (RATE * FM)) as usize;
        let row = &filter()[PHASES - 1 - late.min(PHASES - 1)];
        let (mut l, mut r) = (0i64, 0i64);
        for (i, k) in row.iter().enumerate() {
            let (a, b) = self.recent[(self.at as usize + i) % TAPS];
            l += a as i64 * *k as i64;
            r += b as i64 * *k as i64;
        }
        let level = |v: i64, held: &mut i64| {
            // The output has a capacitor in the way, which lets only changes through.
            *held += (v - *held) >> 11;
            ((v - *held) >> 15).clamp(-32768, 32767) as i16
        };
        let out = [level(l, &mut self.held.0), level(r, &mut self.held.1)];
        if self.output.len() < RATE as usize * 8 {
            self.output.extend(out);
        }
    }

    pub fn write_fm(&mut self, now: u64, port: u8, v: u8) {
        self.run(now);
        self.fm.write(port, v);
        if port & 1 != 0 {
            self.fm.busy_until = now + BUSY;
        }
    }
    pub fn read_fm(&mut self, now: u64) -> u8 {
        self.run(now);
        self.peek_fm(now)
    }
    pub fn peek_fm(&self, now: u64) -> u8 {
        ((now < self.fm.busy_until) as u8) << 7 | self.fm.flags
    }
    pub fn write_psg(&mut self, now: u64, v: u8) {
        self.run(now);
        self.psg.write(v);
    }
}

impl Sync for Sound {
    fn sync(&mut self, s: &mut State) {
        self.fm.sync(s);
        self.psg.sync(s);
        self.next.sync(s);
        self.step.sync(s);
        self.recent.sync(s);
        self.at.sync(s);
        self.between.sync(s);
        self.held.sync(s);
        if s.loading() && self.at as usize >= TAPS {
            s.fail();
            self.at = 0;
        }
    }
}
