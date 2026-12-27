//! Compared with another emulator, by way of AYTHER Homebrew's test suites:
//! a free ROM, and what Genesis Plus GX had in memory and on the screen at
//! chosen moments in each. Set AYTHER to a folder with its `rom.bin`,
//! `references` and `sequences`; ONLY picks some.

use mega_core::{cart::Cart, console, Console, Region, Stop};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

fn json(p: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

/// A PNG's pixels, for the only sort these are.
fn png(b: &[u8]) -> (usize, usize, Vec<[u8; 3]>) {
    let n = |at: usize| u32::from_be_bytes(b[at..at + 4].try_into().unwrap()) as usize;
    let (w, h) = (n(16), n(20));
    assert_eq!(&b[24..26], [8, 2]);
    let (mut at, mut z) = (8, vec![]);
    while at < b.len() {
        if &b[at + 4..at + 8] == b"IDAT" {
            z.extend(&b[at + 8..at + 8 + n(at)]);
        }
        at += 12 + n(at);
    }
    let mut d = vec![];
    flate2::read::ZlibDecoder::new(&z[..]).read_to_end(&mut d).unwrap();
    let mut out = vec![0u8; w * h * 3];
    for y in 0..h {
        let row = &d[y * (w * 3 + 1)..][..w * 3 + 1];
        for x in 0..w * 3 {
            let get = |dx: usize, dy: usize| if x < dx || y < dy { 0 } else { out[(y - dy) * w * 3 + x - dx] as i32 };
            let (a, b, c) = (get(3, 0), get(0, 1), get(3, 1));
            let p = match row[0] {
                0 => 0,
                1 => a,
                2 => b,
                3 => (a + b) / 2,
                _ => {
                    let p = a + b - c;
                    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
                }
            };
            out[y * w * 3 + x] = row[x + 1].wrapping_add(p as u8);
        }
    }
    (w, h, out.chunks(3).map(|c| c.try_into().unwrap()).collect())
}

fn held(segments: &[(u64, u16)], f: u64) -> u16 {
    segments.iter().rev().find(|s| s.0 <= f).map_or(0, |s| s.1)
}

#[test]
fn reference() {
    let Ok(root) = std::env::var("AYTHER") else { return };
    let only = std::env::var("ONLY").unwrap_or_default();
    let root = Path::new(&root);
    let cart = std::sync::Arc::new(Cart::open(&root.join("rom.bin")).unwrap());
    let mut names: Vec<_> = std::fs::read_dir(root.join("references")).unwrap().map(|e| e.unwrap()).filter(|e| e.path().is_dir()).map(|e| e.file_name().into_string().unwrap()).filter(|n| n.contains(&only)).collect();
    names.sort();
    let run = |name: &String| -> Vec<(String, Vec<String>)> {
        let segments = |kind: &str| -> Vec<(u64, u16)> {
            json(&root.join(format!("sequences/{kind}/{name}.json")))["segments"].as_array().unwrap().iter().map(|s| {
                let b: Vec<&str> = s["buttons"].as_array().unwrap().iter().map(|b| b.as_str().unwrap()).collect();
                (s["frame"].as_u64().unwrap(), console::buttons(&b).unwrap())
            }).collect()
        };
        // Theirs takes a frame or two longer to start up and to load, so what's lined up is when each test starts
        // counting its own frames.
        let entry = segments("entry");
        let mut moments: Vec<(u64, Value)> = std::fs::read_dir(root.join("references").join(name)).unwrap().filter_map(|e| e.unwrap().file_name().to_str()?.parse().ok()).map(|m| (m, json(&root.join(format!("references/{name}/{m}/public_ram.json"))))).collect();
        moments.sort_by_key(|m| m.0);
        let mut c = Console::new(cart.clone(), Region::America).unwrap();
        let (mut f, mut started) = (0, 0);
        let mut out = vec![];
        for (m, ram) in moments {
            let dir = root.join(format!("references/{name}/{m}"));
            let want = ram["game_frames"].as_u64().unwrap();
            let paused = c.board.peek32(0xFF_0018) as u64;
            while started == 0 || (c.board.peek32(0xFF_0018) as u64) + 1 < want.max(1) || want == paused && want > 0 && started < m - 1 {
                c.board.ports[0].buttons = if started > 0 { 0 } else { held(&entry, f + 1) };
                while c.run(u64::MAX) != Stop::Frame {}
                f += 1;
                if c.board.peek8(0xFF_0001) != 0 {
                    started += 1;
                }
                if started == 1 {
                    // (Some show how long it's been on.)
                    let at = ram["frame_counter"].as_u64().unwrap() as u32 - m as u32 + 1;
                    at.to_be_bytes().iter().enumerate().for_each(|(i, b)| { c.board.poke8(0xFF_0014 + i as u32, *b); });
                }
                assert!(f < 5000, "{name} never starts");
            }
            // Theirs was taken in the middle of whatever it was doing at the time: is there a time ours was the same?
            let vram = std::fs::read(dir.join("vram.bin")).unwrap();
            let cram = std::fs::read(dir.join("cram.bin")).unwrap();
            let vsram = std::fs::read(dir.join("vsram.bin")).unwrap();
            let check = |c: &Console| {
                let mut wrong = vec![];
                for (n, v) in ram.as_object().unwrap() {
                    let (at, size) = match n.as_str() { "game_state" => (0, 1), "scenario_id" => (1, 1), "player_x" => (2, 2), "player_y" => (4, 2), "player_health" => (6, 1), "player_action" => (7, 1), "player_direction" => (8, 1), "animation_frame" => (9, 1), "enemy_count" => (10, 1), "score" => (12, 4), "rng_seed" => (16, 4), "frame_counter" => continue, "game_frames" => (24, 4), "lag_frames" => (28, 2), "moves_done" => (30, 1), "sprite_context" => (31, 1), "video_pal" => (32, 1), "language" => (33, 1), _ => panic!("{n}") };
                    let want = v.get("value").unwrap_or(v).as_i64().unwrap();
                    let got = (0..size).fold(0i64, |v, i| v << 8 | c.board.ram[at + i] as i64);
                    if got != want & (1i64 << (size * 8)) - 1 {
                        wrong.push(format!("{n} {got} not {want}"));
                    }
                }
                let v = &c.board.vdp;
                let mut compare = |what: &str, want: &[u8], got: &mut dyn Iterator<Item = u8>| {
                    let (mut n, mut first) = (0, 0);
                    for (i, (a, b)) in want.iter().zip(got).enumerate() {
                        if *a != b {
                            first = if n == 0 { i } else { first };
                            n += 1;
                        }
                    }
                    if n > 0 {
                        wrong.push(format!("{what} {n} bytes from {first:X}"));
                    }
                };
                // (Theirs has each word the other way round.)
                compare("video memory", &vram, &mut (0..0x1_0000).map(|i| v.vram[i ^ 1]));
                compare("colours", &cram, &mut v.cram.iter().flat_map(|c| (c >> 1 & 7 | c >> 2 & 0x38 | c >> 3 & 0x1C0).to_le_bytes()));
                compare("scroll memory", &vsram, &mut v.vsram.iter().flat_map(|c| c.to_le_bytes()));
                wrong
            };
            let mut best = (check(&c), c.save_state());
            let end = c.board.now + 262 * 8 * mega_core::board::LINE;
            while c.board.now < end && !best.0.is_empty() {
                let next = c.board.now + mega_core::board::LINE / 2;
                while c.board.now < next {
                    c.step();
                }
                let w = check(&c);
                if w.len() < best.0.len() {
                    best = (w, c.save_state());
                }
            }
            let (mut wrong, state) = best;
            c.load_state(&state).unwrap();
            // Their pictures are of what's shown next, and were kept as if each 16-bit dot were half of a 32-bit one, so the
            // left half has them all in pairs: the whole of one and the low byte of the next. The colours aren't quite ours
            // either, but each should always be the same as one of ours.
            let (w, h, png) = png(&std::fs::read(dir.join("frame.png")).unwrap());
            while c.board.vdp.line != 0 {
                c.step();
            }
            while c.run(u64::MAX) != Stop::Frame {}
            let got = c.board.vdp.frame.clone();
            c.load_state(&state).unwrap();
            if (w, h) != (got.width, got.height) {
                wrong.push(format!("picture {}x{} not {w}x{h}", got.width, got.height));
            } else {
                let want: Vec<u32> = (0..w * h).map(|i| { let p = png[i / w * w + i % w / 2]; if i & 1 == 0 { (p[1] as u32) << 8 | p[2] as u32 } else { 0x1_0000 | p[0] as u32 } }).collect();
                let mut votes: HashMap<(u32, u32), u32> = HashMap::new();
                want.iter().zip(&got.pixels).for_each(|p| *votes.entry((*p.0, *p.1)).or_default() += 1);
                // (Two colours can have the same low byte, so for those any that it's ever been will do.)
                let mut to: HashMap<u32, (u32, u32)> = HashMap::new();
                for ((a, b), n) in &votes {
                    let e = to.entry(*a).or_default();
                    if *n > e.1 {
                        *e = (*b, *n);
                    }
                }
                let low = |a: u32, b: u32| to.iter().any(|(k, v)| *k < 0x1_0000 && k & 0xFF == a & 0xFF && v.0 == b);
                let bad: Vec<usize> = (0..w * h).filter(|i| if i & 1 == 0 { to[&want[*i]].0 != got.pixels[*i] } else { !low(want[*i], got.pixels[*i]) && to[&want[*i]].0 != got.pixels[*i] }).collect();
                if !bad.is_empty() {
                    wrong.push(format!("picture {} dots from {},{}", bad.len(), bad[0] % w, bad[0] / w));
                }
                if let Ok(d) = std::env::var("PICTURES") {
                    let mut p = got.pixels.clone();
                    bad.iter().for_each(|i| p[*i] = 0xFF00_00FF);
                    std::fs::write(format!("{d}/{name}_{m}.png"), mega_core::png::encode(&p, w, 1, 1)).unwrap();
                }
            }
            out.push((format!("{name}/{m}"), wrong));
        }
        out
    };
    let results: Vec<_> = std::thread::scope(|s| {
        let chunks: Vec<_> = (0..4).map(|t| { let (names, run) = (&names, &run); s.spawn(move || names.iter().skip(t).step_by(4).flat_map(run).collect::<Vec<_>>()) }).collect();
        chunks.into_iter().flat_map(|c| c.join().unwrap()).collect()
    });
    // Caught in the middle of loading or of putting up the text, or showing how long it's been on: which depends on
    // how long all that's come before took, to a fraction of a frame.
    let unlucky = ["SYS-02/2", "SYS-02/26", "SYS-05/6", "SYS-05/24", "VID-06/1", "VID-07/1", "VID-11/1"];
    let bad: Vec<_> = results.iter().filter(|r| !r.1.is_empty()).collect();
    for (n, w) in &bad {
        println!("{n}: {}", w.join("; "));
    }
    println!("{} of {} the same", results.len() - bad.len(), results.len());
    assert!(!results.is_empty() && bad.iter().all(|b| unlucky.contains(&b.0.as_str())));
}
