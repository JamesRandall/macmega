//! The whole machine.

use crate::board::Board;
use crate::cart::Cart;
use crate::cpu::Cpu;
use crate::pads::BUTTONS;
use crate::state::{State, Sync};
use crate::vdp::Dma;
use std::sync::Arc;

/// Why the machine stopped running.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stop {
    /// It ran as long as it was asked to.
    Done,
    /// A frame finished.
    Frame,
    /// The debugger stopped it.
    Debugger,
}

/// Where the console was sold, which programs can tell.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Region {
    /// Wherever the cartridge was.
    #[default]
    Auto,
    America,
    Europe,
    Japan,
}
pub const REGIONS: [(&str, Region); 4] = [("auto", Region::Auto), ("america", Region::America), ("europe", Region::Europe), ("japan", Region::Japan)];

impl Region {
    /// A cartridge for more than one gets the first of these.
    pub fn of(self, cart: &Cart) -> Region {
        if self != Region::Auto {
            return self;
        }
        [('U', Region::America), ('J', Region::Japan), ('E', Region::Europe)].iter().find(|r| cart.region.contains(r.0)).map_or(Region::America, |r| r.1)
    }
    pub fn name(self) -> &'static str {
        REGIONS.iter().find(|r| r.1 == self).unwrap().0
    }
}

pub struct Console {
    pub cpu: Cpu,
    pub board: Board,
    pub region: Region,
}

const MAGIC: &[u8; 8] = b"MACMEGA\x01";

impl Console {
    pub fn new(cart: Arc<Cart>, region: Region) -> Result<Console, String> {
        if let Some(n) = cart.needs {
            return Err(format!("“{}” needs {n}, and MacMega can’t do that.", cart.title));
        }
        let mut c = Console { cpu: Cpu::new(), board: Self::board(&cart, region), region };
        c.cpu.reset(&mut c.board);
        Ok(c)
    }
    fn board(cart: &Arc<Cart>, region: Region) -> Board {
        let r = region.of(cart);
        Board::new(cart.clone(), r != Region::Japan, r == Region::Europe)
    }

    /// Off and on again. What's saved on the cartridge stays, and so do the controllers.
    pub fn power_cycle(&mut self) {
        let mut b = Self::board(&self.board.cart, self.region);
        b.save = std::mem::take(&mut self.board.save);
        self.keep(&mut b);
        self.board = b;
        self.cpu = Cpu::new();
        self.cpu.reset(&mut self.board);
    }
    /// What the user's set, rather than the machine.
    fn keep(&self, b: &mut Board) {
        for (new, old) in b.ports.iter_mut().zip(&self.board.ports) {
            *new = crate::pads::Port::new(old.kind);
            new.buttons = old.buttons;
        }
        b.sound.muted = self.board.sound.muted;
        b.vdp.hidden = self.board.vdp.hidden;
        b.vdp.log_changes = self.board.vdp.log_changes;
    }

    /// The Reset button: only the processors notice, and memory keeps what it had.
    pub fn reset(&mut self) {
        let mut b = Self::board(&self.board.cart, self.region);
        let old = &mut self.board;
        std::mem::swap(&mut b.ram, &mut old.ram);
        std::mem::swap(&mut b.save, &mut old.save);
        b.vdp.vram = old.vdp.vram.clone();
        (b.vdp.sat, b.vdp.regs, b.vdp.vsram) = (old.vdp.sat, old.vdp.regs, old.vdp.vsram);
        for (i, v) in old.vdp.cram.into_iter().enumerate() {
            b.vdp.set_cram(0, i, v);
        }
        self.keep(&mut b);
        self.board = b;
        self.cpu.reset(&mut self.board);
    }

    pub fn seconds(&self) -> f64 {
        self.board.now as f64 / self.board.hz() as f64
    }
    /// The 68000's stopped for good.
    pub fn crashed(&self) -> bool {
        self.cpu.halted
    }

    // MARK: Running

    /// One instruction, or an interrupt, or a stretch of DMA that has the processor stopped.
    #[inline]
    pub fn step(&mut self) {
        if self.board.vdp.dma == Dma::Memory {
            self.board.copy();
        } else {
            self.cpu.step(&mut self.board);
        }
        // (Nothing the Z80 does is noticed sooner than this, unless it's looked at.)
        if self.board.now > self.board.z_now + 1000 {
            self.board.catch_up();
        }
    }

    /// Runs until `target`, in clocks since it was switched on, or until a frame finishes.
    pub fn run(&mut self, target: u64) -> Stop {
        while self.board.now < target {
            self.step();
            if self.board.vdp.frame_ready {
                self.board.vdp.frame_ready = false;
                return Stop::Frame;
            }
        }
        Stop::Done
    }

    /// Brings everything up to now, so the sound's all there to be taken.
    pub fn settle(&mut self) {
        self.board.catch_up();
        self.board.vdp.run(self.board.now);
        self.board.sound.run(self.board.now);
    }
    /// Makes the picture be as it is this moment, for when it's stopped partway down one.
    pub fn compose(&mut self) {
        self.board.vdp.compose(self.board.now);
    }
    pub fn take_audio(&mut self, into: &mut Vec<i16>) {
        into.append(&mut self.board.sound.output);
    }

    // MARK: Save states

    fn sync(&mut self, s: &mut State) {
        self.cpu.sync(s);
        self.board.sync(s);
    }

    /// Everything but the cartridge's ROM.
    pub fn save_state(&mut self) -> Vec<u8> {
        let mut s = State::saver();
        s.bytes(&mut MAGIC.clone());
        let mut id = self.board.cart.id;
        id.sync(&mut s);
        self.sync(&mut s);
        s.finish()
    }

    /// Goes back to a saved state. If it can't, the machine's as it was.
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        let mut magic = [0u8; 8];
        let mut id = 0u32;
        let mut s = State::loader(data);
        s.bytes(&mut magic);
        id.sync(&mut s);
        if &magic != MAGIC {
            return Err(if magic[..7] == MAGIC[..7] { "This state is from a different version of MacMega.".into() } else { "This isn’t a MacMega state.".into() });
        }
        if id != self.board.cart.id {
            return Err("This state was saved with a different cartridge.".into());
        }
        let before = self.save_state();
        self.sync(&mut s);
        if !s.complete() {
            let mut b = State::loader(&before[12..]);
            self.sync(&mut b);
            return Err("This state is damaged.".into());
        }
        Ok(())
    }
}

/// Buttons' names as bits.
pub fn buttons(names: &[&str]) -> Result<u16, String> {
    names.iter().try_fold(0, |v, n| BUTTONS.iter().position(|b| b.eq_ignore_ascii_case(n)).map(|i| v | 1 << i).ok_or(format!("“{n}” isn’t a button. They’re: {}.", BUTTONS.join(", "))))
}
