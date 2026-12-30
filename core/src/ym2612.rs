//! The YM2612: its FM, the converter that plays numbers instead of the sixth channel, and its own way out.

pub use crate::opn::{Channel, Operator, PHASES};
use crate::opn::Opn;
use crate::sync_fields;
use std::ops::{Deref, DerefMut};

#[derive(Clone)]
pub struct Ym2612 {
    fm: Opn,
    /// Whether numbers from the program are played instead of channel 6, and the last of them: nine bits.
    pub dac_on: bool,
    pub dac: i16,
    /// Every register, as it was last written: the two halves.
    pub regs: [[u8; 256]; 2],
    address: (u8, u8),
    /// When it's done with the last write. (Whoever writes knows the time.)
    pub busy_until: u64,
}
sync_fields!(Ym2612 { fm, dac_on, dac, regs, address, busy_until });

impl Default for Ym2612 {
    fn default() -> Self {
        // (Both sides of every channel are on.)
        let mut regs = [[0; 256]; 2];
        regs.iter_mut().for_each(|r| r[0xB4..=0xB6].fill(0xC0));
        Ym2612 { fm: Opn::default(), dac_on: false, dac: 0, regs, address: (0, 0), busy_until: 0 }
    }
}

impl Deref for Ym2612 {
    type Target = Opn;
    fn deref(&self) -> &Opn {
        &self.fm
    }
}
impl DerefMut for Ym2612 {
    fn deref_mut(&mut self) -> &mut Opn {
        &mut self.fm
    }
}

impl Ym2612 {
    /// Ports 0 and 2 choose a register of each half, and 1 and 3 say what to put in it.
    pub fn write(&mut self, port: u8, v: u8) {
        self.fm.write(port, v);
        if port & 1 == 0 {
            self.address = (port >> 1 & 1, v);
            return;
        }
        let (half, r) = self.address;
        self.regs[half as usize & 1][r as usize] = v;
        match (half, r) {
            (0, 0x2A) => self.dac = (v as i16 - 128) * 2 | self.dac & 1,
            (0, 0x2B) => self.dac_on = v & 0x80 != 0,
            (0, 0x2C) => self.dac = self.dac & !1 | (v >> 3 & 1) as i16,
            _ => {}
        }
    }

    /// Moves everything on by a sample. This chip plays nine bits of each channel, and clips them as they're added.
    pub fn sample(&mut self) {
        self.fm.sample();
        for c in &mut self.fm.channels {
            c.out = c.heard().fold(0, |t, v| (t + (v as i32 >> 5)).clamp(-256, 255));
        }
    }

    /// Both sides, added up, without what's muted: channels are bits 0 to 5, and the converter's numbers 6.
    pub fn mix(&self, muted: u16) -> (i32, i32) {
        let (mut l, mut r) = (0, 0);
        for (n, c) in self.fm.channels.iter().enumerate() {
            let (voice, v) = if n == 5 && self.dac_on { (6, self.dac as i32) } else { (n, c.out) };
            let v = if muted >> voice & 1 != 0 { 0 } else { v };
            // Its converter has a step in the middle. For a quarter of the time it plays the channel, or if that isn't on
            // this side only the step; and for the rest, only the step.
            let step = if v >= 0 { 1 } else { -1 };
            let v = v + (v >= 0) as i32;
            l += 3 * step + if c.left { v } else { step };
            r += 3 * step + if c.right { v } else { step };
        }
        (l, r)
    }
}
