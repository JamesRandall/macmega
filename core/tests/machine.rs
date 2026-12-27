//! The whole machine, run from the programs that come with it and from small ones made here.

use serde_json::{json, Value};
use mega_core::asm;
use mega_core::cart::{Cart, Save};
use mega_core::console::{buttons, Console, Region, Stop};
use mega_core::expr::Nothing;
use mega_core::session::Session;
use mega_core::vdp::rgb;
use std::path::PathBuf;
use std::sync::Arc;

fn program(n: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/programs").join(n).to_string_lossy().into()
}
fn session(n: &str) -> Session {
    Session::new(&json!({"path": program(n)})).unwrap()
}
fn ask(s: &mut Session, name: &str, a: Value) -> Value {
    s.command(name, &a).unwrap_or_else(|e| panic!("{name}: {e}"))
}
fn frames(s: &mut Session, n: u64) {
    let end = s.console.board.vdp.frame_number + n;
    while s.console.board.vdp.frame_number < end {
        s.run(10_000_000);
    }
}
/// Runs until the debugger stops it, and says why.
#[track_caller]
fn until(s: &mut Session) -> Value {
    for _ in 0..600 {
        if s.run(10_000_000) == Stop::Debugger {
            return ask(s, "stop_reason", Value::Null);
        }
    }
    panic!("it never stopped");
}
/// What the small programs all start with: the VDP set up, with the display off, and macros to write to it.
const SETUP: &str = "
DATA equ $C00000
CTRL equ $C00004
vram macro
 move.l #$40000000+(((\\1)&$3FFF)<<16)+((\\1)>>14),CTRL
 endm
cram macro
 move.l #$C0000000+((\\1)<<16),CTRL
 endm
to macro
 vram \\1
 move.w #\\2,DATA
 endm
start: move.w #$2700,sr
 lea regs(pc),a0
 moveq #18,d0
setup: move.w (a0)+,CTRL
 dbf d0,setup
 vram 0
 move.w #$3FFF,d0
wipe: move.l #0,DATA
 dbf d0,wipe
 bra begin
regs: dc.w $8004,$8114,$8230,$8334,$8407,$8578,$8600,$8700,$8800,$8900,$8AFF,$8B00,$8C81,$8D3D,$8E00,$8F02,$9001,$9100,$9200
begin:
";
fn cart(source: &str) -> Cart {
    Cart::new(&asm::assemble(&format!("{SETUP}{source}\ndone: bra done\n"), None, &Nothing).unwrap().rom().unwrap().1).unwrap()
}
fn small(source: &str) -> Console {
    Console::new(Arc::new(cart(source)), Region::America).unwrap()
}
fn go(c: &mut Console, frames: u32) {
    (0..frames).for_each(|_| { c.run(u64::MAX); });
    c.settle();
}
fn dot(c: &Console, x: usize, y: usize) -> u32 {
    let f = &c.board.vdp.frame;
    f.pixels[y * f.width + x]
}
/// Tiles 1 to 15, all of colours 1 to 15; and colours: red, green, blue and white, in each palette.
fn tiles() -> String {
    let t: String = (1..=15).map(|i| format!(" vram {}\n rept 8\n move.l #${i:x}{i:x}{i:x}{i:x}{i:x}{i:x}{i:x}{i:x},DATA\n endr\n", i * 32)).collect();
    let c: String = (0..4).map(|p| format!(" cram {}\n move.l #$0000000E,DATA\n move.l #$00E00E00,DATA\n move.w #$EEE,DATA\n", p * 32)).collect();
    t + &c
}
const RED: u32 = 0xFF0000FF;
const GREEN: u32 = 0xFF00FF00;
const BLUE: u32 = 0xFFFF0000;
const BLACK: u32 = 0xFF000000;
fn show(source: &str) -> Console {
    let mut c = small(&format!("{}{source}\n move.w #$8144,CTRL", tiles()));
    go(&mut c, 14);
    c
}

#[test]
fn the_same_every_time() {
    for n in ["Hello.asm", "Marbles.asm", "Comets.asm"] {
        let run = || {
            let mut s = session(n);
            for f in 0..200u16 {
                s.input(0, 1, if f > 60 { 8 | (f / 20 % 2) << 4 } else { 0 }, 0, 0);
                frames(&mut s, 1);
            }
            assert!(!s.console.crashed() && s.console.board.sound.output.iter().any(|v| *v != 0), "{n}");
            assert!(s.console.board.vdp.frame.pixels.iter().any(|p| *p != s.console.board.vdp.frame.pixels[0]), "{n} has a picture");
            (s.console.save_state(), s.console.board.vdp.frame.pixels.clone(), std::mem::take(&mut s.console.board.sound.output))
        };
        assert!(run() == run(), "{n}");
    }
}

#[test]
fn states_go_back_to_where_they_were() {
    let mut s = session("Comets.asm");
    frames(&mut s, 40);
    s.run(100_000);
    let state = s.console.save_state();
    s.input(0, 1, 0x80, 0, 0);
    frames(&mut s, 30);
    let (after, picture) = (s.console.save_state(), s.console.board.vdp.frame.pixels.clone());
    s.load_state(&state).unwrap();
    s.input(0, 1, 0x80, 0, 0);
    frames(&mut s, 30);
    assert!(s.console.save_state() == after && s.console.board.vdp.frame.pixels == picture);
    // Ones that are no good are turned down, and nothing's changed.
    let mut bad = after.clone();
    bad.truncate(5000);
    assert!(s.load_state(&bad).is_err() && s.console.save_state() == after);
    assert!(s.load_state(b"nonsense").is_err());
    let other = session("Hello.asm").console.save_state();
    assert!(s.load_state(&other).unwrap_err().contains("different cartridge"));
}

#[test]
fn going_back() {
    let mut s = session("Comets.asm");
    for f in 0..240u16 {
        s.input(0, 1, 8 | (f / 30 % 2) << 5, 0, 0);
        frames(&mut s, 1);
    }
    let (now, state, picture) = (s.console.board.now, s.console.save_state(), s.console.board.vdp.frame.pixels.clone());
    let line = ask(&mut s, "timeline", Value::Null);
    assert!(line["snapshots"].as_array().unwrap().len() >= 7);
    ask(&mut s, "rewind", json!({"seconds": 2}));
    assert!(s.console.seconds() < now as f64 / s.console.board.hz() as f64 - 1.9);
    // And forward again: exactly, what was held and all.
    ask(&mut s, "go_to", json!({"at": now}));
    assert!(s.console.board.now == now && s.console.save_state() == state, "it's all as it was");
    assert!(s.console.board.vdp.frame.pixels == picture, "and so's the picture");

    // An instruction at a time.
    let ran = |s: &Session| s.console.cpu.instructions + s.console.cpu.interrupts;
    let before = ran(&s);
    ask(&mut s, "step", json!({"kind": "into", "count": 25}));
    until(&mut s);
    assert_eq!(ran(&s), before + 25);
    let there = (s.console.cpu.pc, s.console.cpu.d, s.console.board.now);
    ask(&mut s, "step", json!({"kind": "into"}));
    until(&mut s);
    ask(&mut s, "back", Value::Null);
    assert_eq!((s.console.cpu.pc, s.console.cpu.d, s.console.board.now), there);

    // Back to when something was last written.
    ask(&mut s, "add_breakpoint", json!({"kind": "write", "address": "Hold"}));
    let r = ask(&mut s, "reverse_continue", Value::Null);
    assert!(r["reason"]["text"].as_str().unwrap().contains("to Hold"), "{r}");
    assert!(s.console.board.now < there.2);
}

/// What's changed from outside is part of the past too.
#[test]
fn going_back_over_a_change() {
    let mut s = session("Comets.asm");
    frames(&mut s, 60);
    ask(&mut s, "assemble", json!({"address": "$FF8000", "source": "moveq #0,d0\nloop: addq.l #1,d0\nbra loop", "write": true}));
    ask(&mut s, "set_register", json!({"name": "sr", "value": "$2700"}));
    ask(&mut s, "set_register", json!({"name": "pc", "value": "$FF8000"}));
    ask(&mut s, "step", json!({"kind": "into", "count": 20}));
    until(&mut s);
    let (at, d) = (s.console.cpu.pc, s.console.cpu.d[0]);
    assert_eq!((at, d), (0xFF8004, 10));
    ask(&mut s, "back", json!({"count": 2}));
    assert_eq!((s.console.cpu.pc, s.console.cpu.d[0]), (0xFF8004, 9));
    ask(&mut s, "back", json!({"count": 18}));
    assert_eq!(s.console.cpu.pc, 0xFF8000);
}

#[test]
fn breakpoints() {
    let mut s = session("Comets.asm");
    // Its symbols and lines are known, from having been assembled.
    let b = ask(&mut s, "add_breakpoint", json!({"address": "NewShip"}));
    assert!(b["file"].as_str().unwrap().ends_with("Comets.asm") && b["place"] == "NewShip");
    let r = until(&mut s);
    assert_eq!((r["breakpoint"].clone(), r["text"].clone()), (b["id"].clone(), json!("Reached NewShip")));
    // Where it was called from. (NewGame runs on into it.)
    let calls = ask(&mut s, "call_stack", Value::Null);
    let names: Vec<&str> = calls.as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names[0], "NewShip");
    assert!(names[1].starts_with("Main.was"), "{names:?}");
    let clear = json!({"all": true});
    ask(&mut s, "delete_breakpoint", clear.clone());

    // Memory, from the processor, from DMA, and from the other processor.
    ask(&mut s, "add_breakpoint", json!({"kind": "write", "address": "Frame", "length": 4, "condition": "l[Frame] > 3"}));
    assert!(until(&mut s)["text"].as_str().unwrap().contains(" wrote $"));
    ask(&mut s, "delete_breakpoint", clear.clone());
    ask(&mut s, "add_breakpoint", json!({"kind": "read", "address": "Sprites+8", "length": 2}));
    assert!(until(&mut s)["text"].as_str().unwrap().starts_with("DMA read $"));
    ask(&mut s, "delete_breakpoint", clear.clone());
    ask(&mut s, "add_breakpoint", json!({"kind": "write", "address": "Rows"}));
    assert!(until(&mut s)["text"].as_str().unwrap().starts_with("The Z80 wrote $"));
    ask(&mut s, "delete_breakpoint", clear.clone());
    // The same place by another address.
    let mirror = s.symbols.address("Hold").unwrap() & 0xFFFF | 0xE0_0000;
    ask(&mut s, "add_breakpoint", json!({"kind": "access", "address": mirror}));
    let t = until(&mut s)["text"].as_str().unwrap().to_string();
    assert!(t.contains("Hold"), "{t}");
    ask(&mut s, "delete_breakpoint", clear.clone());

    // A log point doesn't stop it; ignoring lets it pass; a line of the picture; an interrupt.
    ask(&mut s, "add_breakpoint", json!({"address": "Fly", "log": "at {w[Ship]} {d0:x}"}));
    ask(&mut s, "add_breakpoint", json!({"address": "Fly", "ignore": 3}));
    let from = s.console.board.vdp.frame_number;
    until(&mut s);
    assert!((3..=4).contains(&(s.console.board.vdp.frame_number - from)));
    assert_eq!(ask(&mut s, "log", Value::Null)["lines"].as_array().unwrap().len(), 4);
    ask(&mut s, "delete_breakpoint", clear.clone());
    ask(&mut s, "add_breakpoint", json!({"kind": "scanline", "address": 100}));
    until(&mut s);
    assert_eq!(s.console.board.vdp.line, 100);
    ask(&mut s, "delete_breakpoint", clear.clone());
    ask(&mut s, "add_breakpoint", json!({"kind": "interrupt", "source": "vertical"}));
    let r = until(&mut s);
    assert_eq!((s.console.board.vdp.line, s.console.cpu.pc), (224, s.symbols.address("BlankInt").unwrap()), "{r}");
    ask(&mut s, "delete_breakpoint", clear);
    for bad in [json!({"address": "nowhere"}), json!({"address": 0xC0_0000}), json!({"address": 0x201}), json!({"address": "Main", "condition": "a +"}), json!({"kind": "odd"})] {
        assert!(s.command("add_breakpoint", &bad).is_err(), "{bad}");
    }
    // Something gone wrong.
    ask(&mut s, "add_breakpoint", json!({"kind": "crash"}));
    ask(&mut s, "assemble", json!({"address": "$FF8000", "source": "move.w 1,d0", "write": true}));
    ask(&mut s, "set_register", json!({"name": "pc", "value": "$FF8000"}));
    assert!(until(&mut s)["text"].as_str().unwrap().starts_with("Address error at"));
}

#[test]
fn stepping() {
    let mut s = session("Comets.asm");
    ask(&mut s, "add_breakpoint", json!({"address": "Main"}));
    until(&mut s);
    ask(&mut s, "delete_breakpoint", json!({"all": true}));
    let source = std::fs::read_to_string(program("Comets.asm")).unwrap();
    let call = source.lines().position(|l| l.contains("bsr     Copy")).unwrap() as u64 + 1;
    let mut step = |k: &str| {
        ask(&mut s, "step", json!({"kind": k}));
        until(&mut s);
        let v = ask(&mut s, "status", Value::Null);
        let pc = v["pc"].as_u64().unwrap();
        (v["place"].as_str().unwrap_or("").to_string(), ask(&mut s, "source_line", json!({"address": pc}))["line"].as_u64().unwrap_or(0), s.console.cpu.a[7])
    };
    let (p, line, sp) = step("line");
    let (_, next, _) = step("line_over");
    assert!(p.starts_with("Main+") && next == line + 1);
    // Over a call, and into and out of one.
    let mut at = step("over");
    while at.1 != call {
        at = step("line_over");
        assert_eq!(at.2, sp);
    }
    let (p, ..) = step("into");
    assert_eq!(p, "Copy");
    let (p, l, s2) = step("out");
    assert!(p.starts_with("Main+") && l == call + 1 && s2 == sp, "{p} {l}");
    ask(&mut s, "step", json!({"kind": "scanline", "line": 30}));
    until(&mut s);
    assert_eq!(s.console.board.vdp.line, 30);
    let f = s.console.board.vdp.frame_number;
    ask(&mut s, "step", json!({"kind": "frame"}));
    until(&mut s);
    assert_eq!(s.console.board.vdp.frame_number, f + 1);
    ask(&mut s, "step", json!({"kind": "to", "address": "Fly"}));
    until(&mut s);
    assert_eq!(s.symbols.describe(s.console.cpu.pc).unwrap(), "Fly");
}

#[test]
fn looking_and_changing() {
    let mut s = session("Hello.asm");
    frames(&mut s, 60);
    let v = ask(&mut s, "disassemble", json!({"address": "Copy", "count": 4, "before": 2}));
    let v = v.as_array().unwrap();
    assert!(v.len() == 4 && v[2]["symbol"] == "Copy" && v[2]["text"].as_str().unwrap().starts_with("lsr.l"), "{v:?}");
    // The Z80's too.
    let v = ask(&mut s, "disassemble", json!({"cpu": "sound", "count": 3, "address": 0}));
    assert_eq!((v[0]["text"].as_str().unwrap().to_lowercase(), v.as_array().unwrap().len()), ("di".into(), 3));
    for n in ["registers", "hardware", "sprites", "status", "cartridge", "trace", "profile", "picture_log"] {
        ask(&mut s, n, Value::Null);
    }
    let h = ask(&mut s, "hardware", Value::Null);
    assert_eq!((h["picture"]["mode"].as_u64(), h["planes"].as_array().unwrap().len(), h["sound"]["voices"].as_array().unwrap().len()), (Some(5), 3, 11));
    assert!(h["copies"].as_array().unwrap().len() >= 2 && h["copies"][0]["kind"] == "memory");
    ask(&mut s, "options", json!({"logPicture": true, "mutedVoices": 0x7FF, "hiddenLayers": 1}));
    frames(&mut s, 60);
    s.console.board.sound.output.clear();
    frames(&mut s, 5);
    assert!(s.console.board.sound.output.iter().all(|v| v.abs() < 8), "it's silent");
    assert!(ask(&mut s, "picture_log", Value::Null)["changes"].as_array().unwrap().iter().any(|c| c["name"] == "Colour" && c["line"].as_u64().unwrap() > 20));
    // All of its memories.
    for (space, at) in [("vram", 0x100u32), ("cram", 4), ("vsram", 8), ("sound", 0x1800), ("ram", 0x8000), ("cpu", 0xFF_9234), ("rom", 0x7000)] {
        ask(&mut s, "poke", json!({"space": space, "address": at, "hex": "0246"}));
        assert_eq!(ask(&mut s, "peek", json!({"space": space, "address": at, "length": 2}))["hex"].as_str().unwrap().replace(' ', ""), "0246", "{space}");
    }
    assert!(s.command("poke", &json!({"space": "cram", "address": 127, "hex": "1234"})).is_err());
    assert!(s.command("poke", &json!({"address": 0x50_1234, "hex": "12"})).is_err());
    let f = ask(&mut s, "search", json!({"hex": "0246"}));
    assert!(f["addresses"].as_array().unwrap().contains(&json!(0xFF_9234)));
    // A patch, and running it; and one for the Z80.
    ask(&mut s, "assemble", json!({"address": "$FF8000", "source": "move.w #$1234,d0\nloop: bra loop", "write": true}));
    assert_eq!(ask(&mut s, "evaluate", json!({"expression": "l[$FF8000]"}))["value"], 0x303C1234);
    ask(&mut s, "assemble", json!({"cpu": "sound", "address": "$1F00", "source": "ld a,5\nloop: jr loop", "write": true}));
    assert_eq!(ask(&mut s, "evaluate", json!({"expression": "l[$A01F00]"}))["value"], 0x3E0518FE);
    ask(&mut s, "set_register", json!({"name": "d1", "value": 0x42}));
    assert_eq!(s.console.cpu.d[1], 0x42);
    // Profiling and tracing.
    ask(&mut s, "profile", json!({"on": true}));
    ask(&mut s, "trace", json!({"on": true}));
    frames(&mut s, 5);
    assert!(ask(&mut s, "profile", json!({"on": false}))["functions"].as_array().unwrap().iter().any(|f| f["name"].as_str().unwrap().starts_with("Lines")));
    assert_eq!(ask(&mut s, "trace", json!({"on": false, "count": 10}))["lines"].as_array().unwrap().len(), 10);
    for (what, w, h) in [("screen", 320, 224), ("tiles", 128, 256), ("map", 512, 256), ("palette", 16, 4), ("sprites", 512, 160), ("sprite", 16, 16)] {
        let p = mega_core::inspect::picture(&s.console, what, &Value::Null).unwrap();
        assert_eq!((p.0, p.1, p.2.len()), (w, h, w * h), "{what}");
    }
    assert!(s.command("nonsense", &Value::Null).is_err());
}

#[test]
fn what_the_cartridge_keeps() {
    let mut s = session("Comets.asm");
    let mut ram = s.console.board.save.clone();
    assert_eq!(ram.len(), 128);
    for (i, v) in [b'C', b'O', b'M', b'T', 0, 1, 0x25, 0].into_iter().enumerate() {
        ram[i * 2 + 1] = v;
    }
    assert!(s.load_ram(&ram));
    frames(&mut s, 60);
    assert_eq!(ask(&mut s, "evaluate", json!({"expression": "l[Best]"}))["value"], 0x12500);
    // Turning it off doesn't lose it.
    ask(&mut s, "power_cycle", Value::Null);
    assert_eq!(s.console.board.save, ram);
    assert_eq!(s.console.board.now, session("Comets.asm").console.board.now, "and it's starting again");
}

#[test]
fn cartridges() {
    let rom = asm::assemble_file(&PathBuf::from(program("Comets.asm")), &Nothing).unwrap().rom().unwrap().1;
    let c = Cart::new(&rom).unwrap();
    assert_eq!((c.title.as_str(), c.region.as_str(), c.sound, c.battery(), &c.save), ("COMETS", "JUE", true, true, &Save::Ram { from: 0x200000, to: 0x20007F, odd: true, even: false }));
    // Interleaved, with a copier's header; bytes the wrong way round; and in a ZIP's or gzip's place, itself.
    let mut padded = rom.clone();
    padded.resize(rom.len().next_multiple_of(16384), 0);
    let whole = Cart::new(&padded).unwrap();
    let mut smd = vec![0; 512];
    (smd[0], smd[8], smd[9], smd[10]) = ((padded.len() / 16384) as u8, 0xAA, 0xBB, 6);
    for b in padded.chunks(16384) {
        smd.extend(b.iter().skip(1).step_by(2));
        smd.extend(b.iter().step_by(2));
    }
    assert_eq!(Cart::new(&smd).unwrap().id, whole.id);
    assert_eq!(Cart::new(&padded.chunks(2).flat_map(|w| [w[1], w[0]]).collect::<Vec<_>>()).unwrap().id, whole.id);
    // Where it's from says which machine it's for.
    let of = |region: &[u8; 3]| {
        let mut r = rom.clone();
        r[0x1F0..0x1F3].copy_from_slice(region);
        let c = Console::new(Arc::new(Cart::new(&r).unwrap()), Region::Auto).unwrap();
        (c.board.pal(), c.board.overseas, c.board.vdp.lines)
    };
    assert_eq!((of(b"JUE"), of(b"E  "), of(b"J  ")), ((false, true, 262), (true, true, 313), (false, false, 262)));
    // Things that need more than a Mega Drive say so.
    let mut r = rom.clone();
    r[0x100..0x110].copy_from_slice(b"SEGA 32X        ");
    assert!(Console::new(Arc::new(Cart::new(&r).unwrap()), Region::Auto).err().unwrap().contains("32X"));
    assert!(Cart::new(b"no").is_err());
}

#[test]
fn banks() {
    // Eight 512K banks, each with its number at the start; and one put where another was.
    let mut r = vec![0u8; 5 << 20];
    let small = cart(" move.b #9,$A130F9\n move.l $200004,$FF0000\n move.b #3,$A130F9\n move.l $200004,$FF0004").rom.clone();
    r[..small.len()].copy_from_slice(&small);
    r[0x100..0x110].copy_from_slice(b"SEGA SSF        ");
    (1..10).for_each(|b| r[(b << 19) + 4..(b << 19) + 8].copy_from_slice(&(b as u32).to_be_bytes()));
    let mut c = Console::new(Arc::new(Cart::new(&r).unwrap()), Region::America).unwrap();
    go(&mut c, 12);
    assert_eq!((c.board.peek32(0xFF_0000), c.board.peek32(0xFF_0004)), (9, 3));
}

#[test]
fn both_sorts_of_pad() {
    // Six reads, with the line going up and down: what a three button pad says, and then what a six does.
    let read = " move.b #$40,$A10003\n move.b #$40,$A10005\n move.b #$40,$A10009\n move.b #$40,$A1000B\n lea $FF0000,a1\n lea $A10003,a0\n bsr ask\n lea $FF0010,a1\n lea $A10005,a0\n bsr ask\n bra done\nask: moveq #3,d0\nask1: move.b #$40,(a0)\n nop\n nop\n move.b (a0),(a1)+\n move.b #0,(a0)\n nop\n nop\n move.b (a0),(a1)+\n dbf d0,ask1\n rts";
    let mut c = Console::new(Arc::new(cart(read)), Region::America).unwrap();
    for (p, kind) in [(0, 1), (1, 3)] {
        c.board.ports[p] = mega_core::pads::Port::new(kind);
        c.board.ports[p].buttons = buttons(&["left", "b", "start", "x"]).unwrap();
    }
    go(&mut c, 14);
    let at = |a: u32| (0..8).map(|i| c.board.peek8(a + i) & 0x3F).collect::<Vec<_>>();
    // Up, down, left, right, B, C; then up, down, 0, 0, A, Start: 0 for held.
    let (first, second) = (0b10_1011, 0b01_0011);
    let six = at(0xFF_0000);
    assert_eq!((six[0], six[1], six[2], six[3], six[5] & 15, six[6] & 15, six[7] & 15), (first, second, first, second, 0, 0b1011, 15), "{six:x?}");
    assert_eq!(at(0xFF_0010), [first, second].repeat(4));
}

#[test]
fn priorities_and_windows() {
    let c = show("
 to $E000,1
 to $C000,2
 to $E002,$8001
 to $C002,2
 to $C004,2
 to $D286,3
 to $F000,128
 to $F002,0
 to $F004,3
 to $F006,128+4
 move.w #$9181,CTRL
 move.w #$9200,CTRL");
    // Sprites are in front of planes, and A of B, unless they've priority.
    assert_eq!([dot(&c, 0, 0), dot(&c, 4, 0), dot(&c, 8, 0), dot(&c, 24, 40)], [GREEN, BLUE, RED, BLUE]);
    // The window's instead of plane A, to the right of 16.
    assert_eq!((dot(&c, 16, 0), dot(&c, 60, 60)), (BLACK, BLACK));
}

#[test]
fn how_many_sprites_there_can_be() {
    // Twenty-four on a line of 256: the first sixteen show, and it says so.
    let mut s = String::from(" move.w #$8C00,CTRL\n");
    for i in 0..24 {
        s += &format!(" to $F000+{}*8,128+10\n to $F002+{}*8,{}\n to $F004+{}*8,1\n to $F006+{}*8,{}\n", i, i, if i == 23 { 0 } else { i + 1 }, i, i, 128 + i * 9);
    }
    let mut c = show(&s);
    let seen = (0..24).filter(|i| dot(&c, i * 9, 12) == RED).count();
    assert_eq!(seen, 16);
    assert!(c.board.vdp.peek_status(c.board.now) & 0x40 != 0);
    go(&mut c, 1);
    // One at 0 across hides what's after it, on its lines.
    let c = show("
 to $F000,128
 to $F002,1
 to $F004,1
 to $F006,128
 to $F008,128
 to $F00A,2
 to $F00C,1
 to $F00E,0
 to $F010,128
 to $F012,$0100
 to $F014,1
 to $F016,128+16");
    assert_eq!([dot(&c, 0, 0), dot(&c, 16, 0), dot(&c, 16, 8)], [RED, BLACK, GREEN]);
    // Two that touch.
    let c = show("
 to $F000,128
 to $F002,1
 to $F004,1
 to $F006,128
 to $F008,130
 to $F00C,1
 to $F00E,132");
    assert!(c.board.vdp.peek_status(c.board.now) & 0x20 != 0);
}

#[test]
fn light_and_shade() {
    let c = show("
 move.w #$8C89,CTRL
 to $E000,1
 to $E002,$8001
 to $E004,1
 to $E006,$8001
 to $F000,128
 to $F002,1
 to $F004,$E00E
 to $F006,128+16
 to $F008,128
 to $F00A,0
 to $F00C,$E00F
 to $F00E,128+24");
    let red = |light: usize| rgb(0xE, light);
    assert_eq!([dot(&c, 0, 0), dot(&c, 8, 0), dot(&c, 16, 0), dot(&c, 24, 0)], [red(0), red(1), red(1), red(0)]);
    assert!(rgb(0x444, 0) < rgb(0x444, 1) && rgb(0x444, 1) < rgb(0x444, 2));
}

#[test]
fn moving_the_planes() {
    // Every line across by its own number, and every other pair of columns down.
    let c = show("
 move.w #$8B07,CTRL
 to $E000,1
 to $E080,2
 vram $F400
 moveq #0,d0
each: move.w #0,DATA
 move.w d0,DATA
 addq.w #1,d0
 cmp.w #224,d0
 bne each
 move.l #$40000010,CTRL
 move.w #0,DATA
 move.w #0,DATA");
    assert_eq!([dot(&c, 0, 0), dot(&c, 5, 5), dot(&c, 4, 5), dot(&c, 12, 5), dot(&c, 13, 5), dot(&c, 10, 10)], [RED, RED, BLACK, RED, BLACK, GREEN]);
    let c = show("
 move.w #$8B04,CTRL
 to $E000,1
 to $E004,1
 to $E084,2
 move.l #$40000010,CTRL
 move.l #0,DATA
 move.l #8,DATA");
    assert_eq!([dot(&c, 0, 0), dot(&c, 16, 0)], [RED, GREEN]);
}

#[test]
fn twice_the_lines() {
    let mut c = show("
 move.w #$8C87,CTRL
 vram $20
 rept 8
 move.l #0,DATA
 endr
 vram $400
 rept 8
 move.l #$11111111,DATA
 endr
 rept 8
 move.l #$22222222,DATA
 endr
 to $E000,$10");
    go(&mut c, 2);
    let f = &c.board.vdp.frame;
eprintln!("{:x?}", (0..20).map(|y| dot(&c, 0, y)).collect::<Vec<_>>());
    assert_eq!((f.width, f.height), (320, 448));
    assert_eq!([dot(&c, 0, 0), dot(&c, 0, 7), dot(&c, 0, 8), dot(&c, 0, 15), dot(&c, 0, 16)], [RED, RED, GREEN, GREEN, BLACK]);
}

#[test]
fn copying() {
    let c = show("
 lea $FF0000,a0
 move.w #255,d0
fill: move.w d0,(a0)+
 dbf d0,fill
 move.w #$8154,CTRL
 move.l #$94019300,CTRL
 move.l #$96809500,CTRL
 move.w #$977F,CTRL
 move.l #$40000082,CTRL
 move.w #$8F01,CTRL
 move.l #$940093FF,CTRL
 move.w #$9780,CTRL
 vram $9000
 dc.w $33FC,0,$C0,4
 move.w #$8F02,CTRL");
    // From memory: 256 words.
    assert_eq!((c.board.vdp.word(0x8000), c.board.vdp.word(0x81FE)), (255, 0));
    // Filling, and copying from one part of video memory to another.
    let c = show("
 move.w #$8154,CTRL
 move.w #$8F01,CTRL
 move.l #$940093FF,CTRL
 move.w #$9780,CTRL
 move.l #$50000082,CTRL
 move.w #$AB00,DATA
wait1: move.w CTRL,d0
 btst #1,d0
 bne wait1
 move.l #$94009310,CTRL
 move.l #$96909500,CTRL
 move.w #$97C0,CTRL
 move.l #$600000C2,CTRL
wait2: move.w CTRL,d0
 btst #1,d0
 bne wait2
 move.w #$8F02,CTRL");
    let v = &c.board.vdp.vram;
    assert!(v[0x9002..0x9100].iter().all(|b| *b == 0xAB), "{:x?}", &v[0x9000..0x9010]);
    assert_eq!(v[0x9102], 0);

    // The 68000 waits for it. With nothing showing, 32768 bytes go at up to 205 a line, less a little.
    let mut c = small("
 move.w #$8114,CTRL
 move.l #$94409300,CTRL
 move.l #$96009500,CTRL
 move.w #$9700,CTRL
 move.w #1,$FF0000
 move.l #$40000080,CTRL
 move.w #2,$FF0000");
    let mut when = |v: u16| {
        while c.board.peek16(0xFF_0000) != v {
            c.step();
        }
        c.board.now
    };
    let (begun, ended) = (when(1), when(2));
    let lines = (ended - begun) as f64 / 3420.0;
    assert!((159.0..163.0).contains(&lines), "{lines}");
}

#[test]
fn lines_and_interrupts() {
    // One every ten lines, and one at the bottom; each writes down where the beam was.
    let source = |rest: &str| format!("
 org 0
 dc.l $FFFE00,start
 dcb.l 26,done
 dc.l line,done,blank
 org $200
{SETUP}
 lea $FF0000,a6
 move.w #$8A09,CTRL
 move.w #$8014,CTRL
 move.w #$8164,CTRL
 move.w #$2300,sr
{rest}
done: bra done
line: move.b $C00008,(a6)+
 rte
blank: move.w $C00008,$FF1000
 addq.w #1,$FF1002
 lea $FF0000,a6
 rte");
    let mut c = Console::new(Arc::new(Cart::new(&asm::assemble(&source(""), None, &Nothing).unwrap().rom().unwrap().1).unwrap()), Region::America).unwrap();
    go(&mut c, 20);
    let lines: Vec<u8> = (0..4).map(|i| c.board.peek8(0xFF_0000 + i)).collect();
    assert_eq!(lines, [9, 19, 29, 39].map(|v| v + lines[0] - 9), "{lines:?}");
    assert!((9..=10).contains(&lines[0]));
    assert_eq!(c.board.peek8(0xFF_1000), 224);
    assert!((5..20).contains(&c.board.peek16(0xFF_1002)));
}

#[test]
fn the_other_processor() {
    // Loaded, let go, and through its window on to the cartridge; and the 68000 can't see its memory without asking.
    let mut c = small("
 move.w #$100,$A11100
 move.w #$100,$A11200
hold: btst #0,$A11100
 bne hold
 lea code(pc),a0
 lea $A00000,a1
 moveq #codeend-code-1,d0
copy: move.b (a0)+,(a1)+
 dbf d0,copy
 move.w #0,$A11200
 nop
 nop
 nop
 move.w #0,$A11100
 move.w #$100,$A11200
 move.w #2000,d0
pause: dbf d0,pause
 move.w #$100,$A11100
hold2: btst #0,$A11100
 bne hold2
 move.b $A01000,$FF0000
 move.b $A01001,$FF0001
 bra done
code: z80
 ld hl,$6000
 ld b,9
bank: ld (hl),0
 djnz bank
 ld a,($8000+$101)
 ld ($1000),a
 ld a,$55
 ld ($1001),a
here: jr here
 endz80
codeend: even");
    go(&mut c, 10);
    assert_eq!((c.board.peek8(0xFF_0000), c.board.peek8(0xFF_0001)), (b'E', 0x55));
}

#[test]
fn tones() {
    // A tone of 1000 Hz, near enough: count how often it goes up through nothing.
    let mut c = small(" move.b #$80,$C00011\n move.b #$07,$C00011\n move.b #$90,$C00011");
    go(&mut c, 10);
    c.board.sound.output.clear();
    go(&mut c, 60);
    let o: Vec<i16> = c.board.sound.output.iter().step_by(2).copied().collect();
    let ups = o.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count() as f64 / (o.len() as f64 / 48000.0);
    let want = 3_579_545.0 / 32.0 / 112.0;
    assert!((ups - want).abs() < 4.0, "{ups} and {want}");
}
