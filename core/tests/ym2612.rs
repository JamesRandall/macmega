//! The FM chip against Nuked OPN2, which was made from photographs of the real one. In data/fm are
//! scripts that set up voices at random and play notes on them; and with each the number of samples
//! and a digest of what Nuked OPN2 played.

use mega_core::ym2612::Ym2612;

fn play(script: &str) -> Vec<(i32, i32)> {
    let mut y = Ym2612::default();
    let mut out = vec![];
    let mut sample = |y: &mut Ym2612| {
        y.sample();
        out.push(y.mix(0));
    };
    for l in script.lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        let n = |i: usize| w[i].parse::<u32>().unwrap();
        match w[0] {
            "w" => {
                // (Its data takes effect as the second of the two samples that writing takes ends.)
                y.write(n(1) as u8 * 2, n(2) as u8);
                sample(&mut y);
                sample(&mut y);
                y.write(n(1) as u8 * 2 + 1, n(3) as u8);
            }
            "s" => (0..n(1)).for_each(|_| sample(&mut y)),
            _ => {}
        }
    }
    out
}

#[test]
fn the_same_as_nuked_opn2() {
    let mut n = 0;
    for f in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/fm")).unwrap() {
        let p = f.unwrap().path();
        let text = std::fs::read_to_string(&p).unwrap();
        // "is SAMPLES DIGEST"
        let want: Vec<&str> = text.lines().next().unwrap().split_whitespace().collect();
        let out = play(&text);
        let count: usize = want[1].parse().unwrap();
        let sum = out[..count].iter().flat_map(|s| [s.0, s.1]).fold(0xCBF2_9CE4_8422_2325u64, |h, v| (h ^ v as u32 as u64).wrapping_mul(0x100_0000_01B3));
        assert_eq!(format!("{sum:016x}"), want[2], "{}", p.display());
        n += 1;
    }
    assert!(n >= 11);
}
