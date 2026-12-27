//! The serial memory some cartridges save to: a clock line and a data line,
//! worked by the program a bit at a time.

use crate::sync_fields;

/// Which bit of which address each line is, and what sort of chip's on the end.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wiring {
    pub size: usize,
    /// Bytes of address: none is the X24C01, which has it where others say who they're talking to.
    pub address: u8,
    pub clock: (u32, u8),
    pub input: (u32, u8),
    pub output: (u32, u8),
}

impl Wiring {
    /// Sega's own.
    pub const SEGA: Wiring = Wiring { size: 128, address: 0, clock: (0x20_0001, 1), input: (0x20_0001, 0), output: (0x20_0001, 0) };
    const EA: Wiring = Wiring { size: 128, address: 0, clock: (0x20_0001, 6), input: (0x20_0001, 7), output: (0x20_0001, 7) };
    const fn acclaim(size: usize) -> Wiring {
        Wiring { size, address: if size > 2048 { 2 } else { 1 }, clock: (0x20_0000, 0), input: (0x20_0001, 0), output: (0x20_0001, 0) }
    }
    const fn codemasters(size: usize) -> Wiring {
        Wiring { size, address: if size > 2048 { 2 } else { 1 }, clock: (0x30_0000, 1), input: (0x30_0000, 0), output: (0x38_0001, 7) }
    }

    /// Cartridges don't say which they have, so it goes by their serial numbers.
    pub fn of(code: &str) -> Option<Wiring> {
        Some(match code {
            "MK-1215" | "MK-1228" | "G-5538" | "PR-1993" | "G-4060" | "00001211" | "G-4524" | "00054503" | "T-12046" | "T-12053" => Self::SEGA,
            "T-50176" | "T-50396" | "T-50446" | "T-50516" | "T-50606" => Self::EA,
            "T-081326" | "T-81033" => Wiring { size: 256, address: 1, clock: (0x20_0001, 1), input: (0x20_0001, 0), output: (0x20_0001, 1) },
            "T-081276" => Self::acclaim(256),
            "T-81406" => Self::acclaim(512),
            "T-081586" => Self::acclaim(2048),
            "T-81476" | "T-81576" => Self::acclaim(8192),
            "T-120106" => Self::codemasters(1024),
            "T-120096" => Self::codemasters(2048),
            "T-120146" => Self::codemasters(8192),
            _ => return None,
        })
    }
}

const IDLE: u8 = 0;
const DEVICE: u8 = 1;
const HIGH: u8 = 2;
const LOW: u8 = 3;
const WRITE: u8 = 4;
const READ: u8 = 5;

#[derive(Clone, Default)]
pub struct Eeprom {
    sda: bool,
    scl: bool,
    pub out: bool,
    phase: u8,
    next: u8,
    shift: u8,
    count: u8,
    address: u32,
}
sync_fields!(Eeprom { sda, scl, out, phase, next, shift, count, address });

impl Eeprom {
    pub fn new() -> Eeprom {
        Eeprom { sda: true, scl: true, out: true, ..Default::default() }
    }
    /// The same, where only one of them might have been set.
    pub fn set_some(&mut self, w: &Wiring, memory: &mut [u8], sda: Option<bool>, scl: Option<bool>) {
        self.set(w, memory, sda.unwrap_or(self.sda), scl.unwrap_or(self.scl));
    }
    /// The program's set the lines. `memory` is what's in the chip.
    pub fn set(&mut self, w: &Wiring, memory: &mut [u8], sda: bool, scl: bool) {
        let (old_sda, old_scl) = (std::mem::replace(&mut self.sda, sda), std::mem::replace(&mut self.scl, scl));
        if scl && old_scl {
            if old_sda && !sda {
                (self.phase, self.count, self.shift, self.out) = (DEVICE, 0, 0, true);
            } else if !old_sda && sda {
                (self.phase, self.out) = (IDLE, true);
            }
            return;
        }
        if scl == old_scl || self.phase == IDLE {
            return;
        }
        if scl {
            if self.phase != READ && self.count < 8 {
                self.shift = self.shift << 1 | sda as u8;
            } else if self.phase == READ && self.count == 8 && sda {
                // It's been told there's no need for more.
                self.next = IDLE;
            }
            self.count += 1;
            return;
        }
        let mask = memory.len() as u32 - 1;
        if self.phase == READ {
            if self.count == 9 {
                self.address = self.address.wrapping_add(1) & mask;
                (self.count, self.phase) = (0, self.next);
            }
            self.out = self.phase != READ || self.count >= 8 || memory[self.address as usize] >> (7 - self.count) & 1 != 0;
        } else if self.count == 8 {
            self.out = !self.take(w, memory, mask);
        } else if self.count == 9 {
            (self.count, self.shift, self.phase, self.out) = (0, 0, self.next, true);
            if self.phase == READ {
                self.out = memory[self.address as usize] >> 7 != 0;
            }
        }
    }
    /// A whole byte's come in. True if it's wanted.
    fn take(&mut self, w: &Wiring, memory: &mut [u8], mask: u32) -> bool {
        let v = self.shift;
        self.next = match self.phase {
            DEVICE if w.address == 0 => {
                self.address = (v >> 1) as u32 & mask;
                if v & 1 != 0 { READ } else { WRITE }
            }
            DEVICE => {
                if v >> 4 != 0b1010 {
                    self.next = IDLE;
                    return false;
                }
                if w.address == 1 {
                    // (The bits that'd say which chip are the top of a bigger one's address.)
                    self.address = (self.address & 0xFF | (v as u32 >> 1 & 7) << 8) & mask;
                }
                if v & 1 != 0 { READ } else if w.address == 2 { HIGH } else { LOW }
            }
            HIGH => {
                self.address = (self.address & 0xFF | (v as u32) << 8) & mask;
                LOW
            }
            LOW => {
                self.address = (self.address & !0xFF | v as u32) & mask;
                WRITE
            }
            _ => {
                memory[self.address as usize] = v;
                // It goes round within a page.
                let page = if w.address == 0 { 3 } else if w.size <= 256 { 7 } else if w.size <= 2048 { 15 } else { 31 };
                self.address = self.address & !page | self.address.wrapping_add(1) & page;
                WRITE
            }
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bench(Eeprom, Wiring, Vec<u8>);
    impl Bench {
        fn set(&mut self, sda: bool, scl: bool) {
            self.0.set(&self.1, &mut self.2, sda, scl);
        }
        fn start(&mut self) {
            self.set(true, false);
            self.set(true, true);
            self.set(false, true);
            self.set(false, false);
        }
        fn send(&mut self, v: u8) -> bool {
            for i in (0..8).rev() {
                let d = v >> i & 1 != 0;
                self.set(d, false);
                self.set(d, true);
                self.set(d, false);
            }
            self.set(true, true);
            let ok = !self.0.out;
            self.set(true, false);
            ok
        }
        fn get(&mut self, more: bool) -> u8 {
            let v = (0..8).fold(0, |v, _| {
                self.set(true, true);
                let v = v << 1 | self.0.out as u8;
                self.set(true, false);
                v
            });
            self.set(!more, true);
            self.set(!more, false);
            v
        }
        fn stop(&mut self) {
            self.set(false, false);
            self.set(false, true);
            self.set(true, true);
        }
    }

    #[test]
    fn remembers() {
        for (w, name) in [(Wiring::SEGA, 0), (Wiring::acclaim(256), 1), (Wiring::acclaim(8192), 2)] {
            let mut b = Bench(Eeprom::new(), w, vec![0xFF; w.size]);
            let aim = |b: &mut Bench| {
                b.start();
                match name {
                    0 => assert!(b.send(0x20 << 1)),
                    1 => assert!(b.send(0xA0) && b.send(0x20)),
                    _ => assert!(b.send(0xA0) && b.send(0x01) && b.send(0x20)),
                }
            };
            aim(&mut b);
            assert!(b.send(0x5A) && b.send(0xC3));
            b.stop();
            let at = if name == 2 { 0x120 } else { 0x20 };
            assert_eq!(b.2[at..at + 3], [0x5A, 0xC3, 0xFF]);
            if name == 0 {
                b.start();
                assert!(b.send(0x20 << 1 | 1));
            } else {
                aim(&mut b);
                b.start();
                assert!(b.send(0xA1));
            }
            assert_eq!((b.get(true), b.get(true), b.get(false)), (0x5A, 0xC3, 0xFF));
            b.stop();
        }
    }
}
