//! The machine described as JSON, for the debugger and for agents; and its video memory as pictures.

use crate::board::Board;
use crate::cart::{Cart, Save};
use crate::console::Console;
use crate::names;
use crate::pads::{BUTTONS, MOUSE, MOUSE_BUTTONS, PORTS};
use crate::sound::VOICES;
use crate::vdp::{self, Dma, Target, Vdp};
use crate::ym2612::{Channel, PHASES};
use serde_json::{json, Value};

pub fn registers(c: &Console) -> Value {
    let z = &c.cpu;
    let s = &c.board.z80;
    let (usp, ssp) = z.stacks();
    let r = |n: &str, v: u32, bits: u32| json!({"name": n, "value": v, "bits": bits});
    let letters = |v: u32, names: &str| names.chars().rev().enumerate().map(|(i, c)| if v >> i & 1 != 0 { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }).collect::<Vec<_>>().into_iter().rev().collect::<String>();
    let main: Vec<Value> = (0..8).map(|i| r(&format!("D{i}"), z.d[i], 32)).chain((0..8).map(|i| r(&format!("A{i}"), z.a[i], 32))).chain([r("PC", z.pc, 24), r("SR", z.sr() as u32, 16), r("USP", usp, 32), r("SSP", ssp, 32)]).collect();
    json!({
        "pc": z.pc, "sr": z.sr(), "flags": letters(z.ccr() as u32, "xnzvc"), "supervisor": z.s, "mask": z.mask, "stopped": z.stopped, "halted": z.halted, "instructions": z.instructions, "interrupts": z.interrupts, "exceptions": z.exceptions,
        "main": main,
        "sound": [
            r("Z_PC", s.pc as u32, 16), r("Z_AF", s.af() as u32, 16), r("Z_BC", s.bc() as u32, 16), r("Z_DE", s.de() as u32, 16), r("Z_HL", s.hl() as u32, 16), r("Z_IX", s.ix as u32, 16), r("Z_IY", s.iy as u32, 16), r("Z_SP", s.sp as u32, 16),
        ],
        "soundFlags": letters(s.af() as u32 & 0xFF, "szyhxpnc"),
    })
}

/// An FM channel's note in hertz: `f` and `block` as it's told them.
fn hertz(f: u16, block: u8, hz: f64) -> f64 {
    f as f64 * (1u32 << block) as f64 * hz / 1008.0 / (1 << 21) as f64
}

fn fm(i: usize, c: &Channel, b: &Board) -> Value {
    let carriers: &[usize] = match c.algorithm { 0..=3 => &[3], 4 => &[1, 3], 5 | 6 => &[1, 2, 3], _ => &[0, 1, 2, 3] };
    // (They're kept in the chip's order: 1, 3, 2, 4.)
    let op = |n: usize| &c.ops[[0, 2, 1, 3][n]];
    // It's as loud as the loudest of what's heard.
    let loud = carriers.iter().map(|&n| op(n)).min_by_key(|o| o.envelope as u32 + ((o.level as u32) << 3)).unwrap();
    let quiet = (loud.envelope as u32 + ((loud.level as u32) << 3)).min(1023);
    let on = quiet < 1000;
    json!({
        "voice": i, "name": VOICES[i], "kind": "fm", "phase": if !on { "off" } else { PHASES[loud.state as usize & 3] }, "level": 1023 - quiet, "volume": [c.left as u8 * 127, c.right as u8 * 127],
        "hz": hertz(c.frequency, c.block, b.hz() as f64), "output": c.out, "muted": b.sound.muted >> i & 1 != 0,
        "algorithm": c.algorithm, "feedback": c.feedback, "tremolo": c.tremolo, "vibrato": c.vibrato, "frequency": c.frequency, "block": c.block,
        "operators": (0..4).map(|n| { let o = op(n); json!({
            "key": o.key, "phase": PHASES[o.state as usize & 3], "envelope": o.envelope, "level": o.level, "multiple": o.multiple, "detune": o.detune, "attack": o.attack, "decay": o.decay, "sustain": o.sustain, "sustainLevel": o.sustain_level,
            "release": o.release, "keyScale": o.key_scale, "tremolo": o.tremolo, "ssg": o.ssg, "heard": carriers.contains(&n),
        }) }).collect::<Vec<_>>(),
    })
}

fn target(t: Target) -> &'static str {
    match t { Target::Vram => "VRAM", Target::Cram => "CRAM", Target::Vsram => "VSRAM", Target::Nowhere => "nowhere" }
}

pub fn hardware(c: &Console) -> Value {
    let b = &c.board;
    let v = &b.vdp;
    let r = &v.regs;
    let kind = |d: Dma| match d { Dma::None => "off", Dma::Memory => "memory", Dma::Fill => "fill", Dma::Copy => "copy" };
    let picture = json!({
        "mode": if v.mode5() { 5 } else { 4 }, "h40": v.h40(), "width": v.width(), "height": v.height(), "display": v.display(), "vblank": v.vblank(), "line": v.line, "lines": v.lines, "dot": v.dot(b.now), "frame": v.frame_number, "pal": v.pal,
        "refresh": b.refresh_rate(), "interlaced": v.interlaced(), "double": v.double(), "shadows": v.shadows(), "backdrop": r[7] & 63, "backdropColour": colour(v, r[7] as usize & 63), "leftColumnBlank": r[0] & 0x20 != 0,
        "scrollAddress": v.scroll_address(), "scrollsAcross": (["the whole screen", "the first 8 lines over", "every 8 lines", "every line"][r[11] as usize & 3]), "scrollsDown": if r[11] & 4 != 0 { "every 2 tiles" } else { "the whole screen" },
        "address": v.address, "code": v.code, "target": target(v.target()), "increment": r[15], "hidden": v.hidden,
    });
    let (w, h) = v.plane_size();
    let (first, second) = (v.word(v.scroll_address()) & 0x3FF, v.word(v.scroll_address() + 2) & 0x3FF);
    let planes: Vec<Value> = (0..2).map(|i| json!({"name": (["A", "B"][i]), "address": v.plane_address(i), "size": [w, h], "scroll": [([first, second][i]), v.vsram[i]], "hidden": v.hidden >> i & 1 != 0})).chain([json!({
        "name": "Window", "address": v.window_address(), "size": [if v.h40() { 64 } else { 32 }, 32], "across": {"from": (r[17] & 31) * 2, "right": r[17] & 0x80 != 0}, "down": {"from": r[18] & 31, "below": r[18] & 0x80 != 0},
        "used": r[17] & 0x9F != 0 || r[18] & 0x9F != 0, "hidden": v.hidden & vdp::HIDE_WINDOW != 0,
    })]).collect();
    let status = v.peek_status(b.now);
    let copies: Vec<Value> = v.last_copies.iter().map(|x| json!({
        "line": x.line, "kind": kind(x.kind), "from": x.from, "to": x.to, "target": match x.target { vdp::CRAM => "CRAM", vdp::VSRAM => "VSRAM", _ => "VRAM" }, "length": x.length,
    })).collect();
    let pads: Vec<Value> = b.ports[..2].iter().map(|p| {
        let names: &[&str] = if p.kind == MOUSE { &MOUSE_BUTTONS } else { &BUTTONS };
        json!({"kind": PORTS[p.kind as usize & 3], "buttons": names.iter().enumerate().filter(|(i, _)| p.buttons >> i & 1 != 0).map(|x| *x.1).collect::<Vec<_>>()})
    }).collect();
    let y = &b.sound.fm;
    let p = &b.sound.psg;
    let mut voices: Vec<Value> = y.channels.iter().enumerate().map(|(i, c)| fm(i, c, b)).collect();
    voices.push(json!({"voice": 6, "name": VOICES[6], "kind": "dac", "phase": if y.dac_on { "on" } else { "off" }, "level": if y.dac_on { (y.dac as i32).unsigned_abs() } else { 0 }, "volume": [y.channels[5].left as u8 * 127, y.channels[5].right as u8 * 127], "hz": 0, "output": y.dac, "muted": b.sound.muted & 0x40 != 0}));
    voices.extend((0..4).map(|i| json!({
        "voice": 7 + i, "name": VOICES[7 + i], "kind": if i == 3 { "noise" } else { "psg" }, "phase": if p.quiet[i] == 15 { "off" } else { "on" }, "level": (15 - p.quiet[i] as u32) * 68, "volume": [127, 127], "hz": p.hz(i, b.hz() as f64), "output": 0,
        "muted": b.sound.muted >> (7 + i) & 1 != 0, "quiet": p.quiet[i], "period": if i < 3 { p.periods[i] } else { p.noise as u16 }, "white": i == 3 && p.noise & 4 != 0,
    })));
    json!({
        "picture": picture, "planes": planes, "sprites": {"address": v.sprites_address(), "limit": v.sprite_limit(), "perLine": v.width() / 16, "tooMany": status & 0x40 != 0, "touching": status & 0x20 != 0},
        "dma": {"on": r[1] & 0x10 != 0, "running": kind(v.dma), "left": if v.dma == Dma::None { 0 } else { v.dma_length() }, "source": v.dma_source()}, "copies": copies,
        "interrupts": {"vertical": r[1] & 0x20 != 0, "line": r[0] & 0x10 != 0, "every": r[10] as u32 + 1, "external": r[11] & 8 != 0, "verticalWaiting": v.vint, "lineWaiting": v.hint, "level": v.level()},
        "registers": r.iter().enumerate().map(|(i, x)| json!({"register": i, "name": names::VDP[i], "value": x})).collect::<Vec<_>>(),
        "pads": pads,
        "z80": {"running": !b.bus_asked && !b.z_reset, "reset": b.z_reset, "busTaken": b.bus_asked, "bank": (b.z_bank as u32) << 15, "pc": b.z80.pc, "halted": b.z80.halted},
        "sound": {"voices": voices, "dac": y.dac_on, "special": y.mode >> 6, "timers": [{"count": y.count_a, "over": y.flags & 1 != 0}, {"count": y.count_b, "over": y.flags & 2 != 0}], "registers": [y.regs[0].to_vec(), y.regs[1].to_vec()]},
        "banks": if b.cart.banked { json!(b.banks) } else { Value::Null }, "saveMemoryOn": b.save_on && b.cart.battery(),
    })
}

pub fn cart(c: &Cart) -> Value {
    json!({
        "title": c.title, "domestic": c.domestic, "region": c.region_name(), "regions": c.region, "pal": c.region == "E", "layout": c.layout_name(), "supported": c.needs.is_none(), "needs": c.needs, "size": c.rom.len(), "ram": c.save_size(), "battery": c.battery(),
        "save": match c.save { Save::None => "none", Save::Ram { .. } => "ram", Save::Eeprom(_) => "eeprom" }, "saveAddress": match c.save { Save::Ram { from, .. } => json!(from), _ => Value::Null },
        "code": c.code, "maker": c.maker, "version": c.version, "devices": c.devices, "checksum": c.checksum, "checksumOK": c.sound, "id": format!("{:08x}", c.id),
    })
}

pub fn sprites(c: &Console) -> Value {
    let v = &c.board.vdp;
    // Which are in the list that the machine follows, and in what order.
    let mut order = [None; 80];
    let mut n = 0;
    for k in 0..v.sprite_limit() {
        order[n] = Some(k);
        n = v.sat[n][3] as usize & 0x7F;
        if n == 0 || n >= v.sprite_limit() || order[n].is_some() {
            break;
        }
    }
    let height = v.height() as i32 * if v.double() { 2 } else { 1 };
    let tall = if v.double() { 16 } else { 8 };
    (0..v.sprite_limit()).map(|n| {
        let (x, y, w, h, name) = v.sprite(n);
        let (pw, ph) = (w as i32 * 8, h as i32 * tall);
        json!({
            "number": n, "x": x, "y": y, "width": pw, "height": ph, "tile": name & 0x7FF, "address": (name as u32 & 0x7FF) * tall as u32 * 4 & 0xFFFF, "palette": name >> 13 & 3, "priority": name >> 15, "flipX": name & 0x800 != 0, "flipY": name & 0x1000 != 0,
            "link": v.sat[n][3] & 0x7F, "order": order[n], "visible": order[n].is_some() && x > -pw && x < v.width() as i32 && y > -ph && y < height,
        })
    }).collect()
}

const CLEAR: u32 = 0;

fn colour(v: &Vdp, i: usize) -> u32 {
    vdp::rgb(v.cram[i & 63], 1)
}

/// Video memory as a picture: `tiles`, `map`, `sprites`, `sprite`, `palette` or `screen`. RGBA, clear where there's nothing.
pub fn picture(c: &Console, what: &str, a: &Value) -> Result<(usize, usize, Vec<u32>), String> {
    let v = &c.board.vdp;
    let number = |k: &str, or: u64| a[k].as_u64().unwrap_or(or) as usize;
    // (Tiles are twice as tall when there are twice the lines.)
    let tall = if v.double() { 16 } else { 8 };
    let dot = |at: usize, x: usize, y: usize| {
        let b = v.vram[at + y * 4 + x / 2 & 0xFFFF];
        (if x & 1 == 0 { b >> 4 } else { b & 15 }) as usize
    };
    let put = |out: &mut Vec<u32>, w: usize, x: usize, y: usize, c: u32| if x < w { if let Some(o) = out.get_mut(y * w + x) { *o = c } };
    let name = |out: &mut Vec<u32>, w: usize, x: usize, y: usize, e: usize| {
        for (dy, dx) in (0..tall).flat_map(|y| (0..8).map(move |x| (y, x))) {
            let k = dot((e & 0x7FF) * tall * 4, if e & 0x800 != 0 { 7 - dx } else { dx }, if e & 0x1000 != 0 { tall - 1 - dy } else { dy });
            if k != 0 {
                put(out, w, x + dx, y + dy, colour(v, (e >> 13 & 3) * 16 + k));
            }
        }
    };
    Ok(match what {
        "screen" => (v.frame.width, v.frame.height, v.frame.pixels.clone()),
        "palette" => (16, 4, (0..64).map(|i| colour(v, i)).collect()),
        "tiles" => {
            let (at, palette) = (number("address", 0), number("palette", 0) & 3);
            let columns = number("columns", 16).clamp(1, 64);
            let rows = number("rows", 32).clamp(1, 128);
            let w = columns * 8;
            let mut out = vec![CLEAR; w * rows * tall];
            for t in 0..columns * rows {
                for (y, x) in (0..tall).flat_map(|y| (0..8).map(move |x| (y, x))) {
                    let k = dot(at + t * tall * 4, x, y);
                    if k != 0 {
                        put(&mut out, w, t % columns * 8 + x, t / columns * tall + y, colour(v, palette * 16 + k));
                    }
                }
            }
            (w, rows * tall, out)
        }
        "map" => {
            let (at, (cols, rows)) = match a["plane"].as_str().unwrap_or("a").to_lowercase().as_str() {
                "a" => (v.plane_address(0), v.plane_size()),
                "b" => (v.plane_address(1), v.plane_size()),
                "window" => (v.window_address(), (if v.h40() { 64 } else { 32 }, 32)),
                p => return Err(format!("There’s no plane “{p}”: it’s a, b or window.")),
            };
            let mut out = vec![CLEAR; cols * 8 * rows * tall];
            for (y, x) in (0..rows).flat_map(|y| (0..cols).map(move |x| (y, x))) {
                name(&mut out, cols * 8, x * 8, y * tall, v.word(at + (y * cols + x) * 2) as usize);
            }
            (cols * 8, rows * tall, out)
        }
        "sprite" | "sprites" => {
            let one = |out: &mut Vec<u32>, wide: usize, n: usize, ox: usize, oy: usize| {
                let (_, _, w, h, e) = v.sprite(n);
                let e = e as usize;
                for (y, x) in (0..h).flat_map(|y| (0..w).map(move |x| (y, x))) {
                    let (cx, cy) = (if e & 0x800 != 0 { w - 1 - x } else { x }, if e & 0x1000 != 0 { h - 1 - y } else { y });
                    name(out, wide, ox + x * 8, oy + y * tall, e & 0xF800 | (e & 0x7FF) + cx * h + cy & 0x7FF);
                }
            };
            if what == "sprite" {
                let n = number("number", 0).min(79);
                let (_, _, w, h, _) = v.sprite(n);
                let mut out = vec![CLEAR; w * 8 * h * tall];
                one(&mut out, w * 8, n, 0, 0);
                (w * 8, h * tall, out)
            } else {
                // All of them, sixteen to a row, each in as much room as the largest takes.
                let mut out = vec![CLEAR; 32 * 16 * tall * 4 * 5];
                (0..80).for_each(|n| one(&mut out, 32 * 16, n, n % 16 * 32, n / 16 * tall * 4));
                (32 * 16, tall * 4 * 5, out)
            }
        }
        _ => return Err(format!("There’s no picture of “{what}”: it’s screen, tiles, map, sprites, sprite or palette.")),
    })
}
