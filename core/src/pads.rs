//! What's plugged into the two ports at the front: pads with three buttons
//! or six, and the mouse.

use crate::sync_fields;

/// In the order of the bits in `Port::buttons`.
pub const BUTTONS: [&str; 12] = ["up", "down", "left", "right", "a", "b", "c", "start", "x", "y", "z", "mode"];
/// `Port::kind`s.
pub const PORTS: [&str; 4] = ["none", "pad", "mouse", "pad3"];
pub const PAD: u8 = 1;
pub const MOUSE: u8 = 2;
pub const PAD3: u8 = 3;
/// A mouse's buttons, in `Port::buttons`.
pub const MOUSE_BUTTONS: [&str; 4] = ["left", "right", "middle", "start"];

/// How long a six-button pad waits before it forgets how many times it's been asked: about 1.5 ms.
const FORGET: u64 = 80_000;

#[derive(Clone, Default)]
pub struct Port {
    pub kind: u8,
    pub buttons: u16,
    /// How far a mouse has moved that nobody's asked about yet.
    pub dx: i16,
    pub dy: i16,
    /// What the program's driving the lines to, and which of them it's driving.
    pub data: u8,
    pub control: u8,
    pub serial: u8,
    lines: u8,
    /// How many times it's been asked, and when it last was.
    step: u8,
    at: u64,
    moved: (i16, i16),
}
sync_fields!(Port { kind, buttons, dx, dy, data, control, serial, lines, step, at, moved });

const TH: u8 = 0x40;
const TR: u8 = 0x20;

impl Port {
    pub fn new(kind: u8) -> Port {
        Port { kind, lines: 0x7F, ..Default::default() }
    }
    /// Something else is plugged in: but the program still has the lines as it did.
    pub fn plug(&mut self, kind: u8) {
        *self = Port { data: self.data, control: self.control, lines: self.lines, ..Port::new(kind) };
    }

    fn held(&self, i: u8) -> u8 {
        (self.buttons >> i & 1) as u8
    }

    pub fn write_data(&mut self, now: u64, v: u8) {
        self.data = v;
        self.drive(now);
    }
    pub fn write_control(&mut self, now: u64, v: u8) {
        self.control = v;
        self.drive(now);
    }
    fn drive(&mut self, now: u64) {
        // (Lines nobody's driving are pulled up.)
        let new = self.data & self.control | !self.control & 0x7F;
        let changed = std::mem::replace(&mut self.lines, new) ^ new;
        if self.kind == MOUSE {
            if new & TH != 0 {
                self.step = 0;
            } else if changed & TH != 0 {
                self.step = 1;
            } else if changed & TR != 0 && self.step < 9 {
                self.step += 1;
                if self.step == 4 {
                    self.moved = (self.dx, self.dy);
                    (self.dx, self.dy) = (0, 0);
                }
            }
        } else if changed & TH != 0 {
            if now > self.at + FORGET {
                self.step = 0;
            }
            self.at = now;
            if new & TH == 0 {
                self.step = self.step.wrapping_add(1);
            }
        }
    }

    pub fn read_data(&self, now: u64) -> u8 {
        let v = match self.kind {
            PAD | PAD3 => self.pad(now),
            MOUSE => self.mouse(),
            _ => 0x7F,
        };
        self.data & (self.control | 0x80) | v & !self.control & 0x7F
    }

    fn pad(&self, now: u64) -> u8 {
        let high = self.lines & TH != 0;
        let step = if self.kind == PAD3 || now > self.at + FORGET { 0 } else { self.step };
        let bits = |l: [u8; 6]| l.iter().fold(0, |v, i| v << 1 | self.held(*i));
        // (Pressed is low.)
        let pressed = match (high, step) {
            (true, 3) => bits([6, 5, 11, 8, 9, 10]),
            (true, _) => bits([6, 5, 3, 2, 1, 0]),
            (false, 3) => bits([7, 4, 0, 0, 0, 0]) & 0x30 | 0x0F,
            (false, 4) => bits([7, 4, 0, 0, 0, 0]) & 0x30,
            (false, _) => bits([7, 4, 0, 0, 1, 0]) & 0x33 | 0x0C,
        };
        !pressed & 0x3F | (high as u8) << 6
    }

    /// Ten nibbles, one each time TR's changed. TL says it's ready by copying it.
    fn mouse(&self) -> u8 {
        let (dx, dy) = (self.moved.0.clamp(-255, 255), (-self.moved.1).clamp(-255, 255));
        let (over_x, over_y) = (self.moved.0 != dx, -self.moved.1 != dy);
        let nibble = match self.step {
            0 => 0,
            1 => 0xB,
            2 | 3 => 0xF,
            4 => (over_y as u8) << 3 | (over_x as u8) << 2 | ((dy < 0) as u8) << 1 | (dx < 0) as u8,
            5 => (self.buttons & 15) as u8,
            6 => (dx as u8) >> 4,
            7 => dx as u8 & 15,
            8 => (dy as u8) >> 4,
            _ => dy as u8 & 15,
        };
        nibble | (self.lines & TR) >> 1 | self.lines & (TH | TR)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(p: &mut Port, now: u64, high: bool) -> u8 {
        p.write_data(now, if high { TH } else { 0 });
        p.read_data(now) & 0x7F
    }

    #[test]
    fn six_buttons() {
        let mut p = Port::new(PAD);
        p.write_control(0, TH);
        p.write_data(0, TH);
        // B, start, right and Z.
        p.buttons = 1 << 5 | 1 << 7 | 1 << 3 | 1 << 10;
        let t = 1_000_000;
        assert_eq!(ask(&mut p, t, false), 0x13);
        assert_eq!(ask(&mut p, t, true), 0x67);
        assert_eq!(ask(&mut p, t, false), 0x13);
        ask(&mut p, t, true);
        // The third time it says that it's got six; and then what they are.
        assert_eq!(ask(&mut p, t, false), 0x10);
        assert_eq!(ask(&mut p, t, true), 0x6E);
        assert_eq!(ask(&mut p, t, false), 0x1F);
        // And after a while it's forgotten.
        assert_eq!(ask(&mut p, t + 100_000, true), 0x67);
        p.kind = PAD3;
        for _ in 0..4 {
            assert_eq!(ask(&mut p, t, false), 0x13);
            assert_eq!(ask(&mut p, t, true), 0x67);
        }
    }

    #[test]
    fn mouse() {
        let mut p = Port::new(MOUSE);
        p.write_control(0, TH | TR);
        p.write_data(0, TH | TR);
        (p.dx, p.dy, p.buttons) = (-3, 0x25, 1);
        assert_eq!(p.read_data(0) & 15, 0);
        let mut tr = TR;
        p.write_data(0, tr);
        let mut got = vec![p.read_data(0) & 15];
        for _ in 0..8 {
            tr ^= TR;
            p.write_data(0, tr);
            assert_eq!(p.read_data(0) >> 4 & 1, tr >> 5);
            got.push(p.read_data(0) & 15);
        }
        // Up's positive to it, and down's positive to us.
        assert_eq!(got, [0xB, 0xF, 0xF, 3, 1, 0xF, 0xD, 0xD, 0xB]);
        assert_eq!((p.dx, p.dy), (0, 0));
    }
}
