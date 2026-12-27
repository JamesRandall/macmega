//! What the hardware's registers are called.

/// The 68000's side of everything.
pub const REGISTERS: [(u32, &str); 24] = [
    (0xA0_4000, "FM_ADDR0"), (0xA0_4001, "FM_DATA0"), (0xA0_4002, "FM_ADDR1"), (0xA0_4003, "FM_DATA1"), (0xA0_6000, "Z80_BANK"),
    (0xA1_0001, "VERSION"), (0xA1_0003, "PAD1_DATA"), (0xA1_0005, "PAD2_DATA"), (0xA1_0007, "EXT_DATA"), (0xA1_0009, "PAD1_CTRL"), (0xA1_000B, "PAD2_CTRL"), (0xA1_000D, "EXT_CTRL"),
    (0xA1_0013, "PAD1_SERIAL"), (0xA1_0019, "PAD2_SERIAL"), (0xA1_001F, "EXT_SERIAL"), (0xA1_1100, "Z80_BUSREQ"), (0xA1_1200, "Z80_RESET"), (0xA1_30F1, "SRAM_ON"), (0xA1_4000, "TMSS"),
    (0xC0_0000, "VDP_DATA"), (0xC0_0004, "VDP_CTRL"), (0xC0_0008, "VDP_HV"), (0xC0_0011, "PSG"), (0xC0_001C, "VDP_DEBUG"),
];

/// A register's name, for an address it's at. The high half of a word is as good as the low.
pub fn hardware(a: u32) -> Option<String> {
    let a = a & 0xFF_FFFF;
    if (0xA1_30F3..=0xA1_30FF).contains(&(a | 1)) {
        return Some(format!("ROM_BANK{}", (a >> 1 & 7)));
    }
    let find = |a: u32| REGISTERS.iter().find(|r| r.0 == a).map(|r| r.1.to_string());
    match a >> 16 {
        0xA0 => find(a),
        0xA1 => find(a).or_else(|| find(a | 1)),
        0xC0 => match a & 0x1F {
            0..=7 => find(a & !3),
            8..=15 => find(0xC0_0008),
            0x10..=0x17 => find(0xC0_0011),
            _ => find(0xC0_001C),
        },
        _ => None,
    }
}
pub fn address(n: &str) -> Option<u32> {
    all().find(|r| r.0.eq_ignore_ascii_case(n)).map(|r| r.1)
}
pub fn all() -> impl Iterator<Item = (String, u32)> {
    REGISTERS.iter().map(|r| (r.1.to_string(), r.0)).chain((1..8).map(|i| (format!("ROM_BANK{i}"), 0xA1_30F1 + i * 2)))
}

/// The VDP's registers.
pub const VDP: [&str; 24] = [
    "Mode 1", "Mode 2", "Plane A address", "Window address", "Plane B address", "Sprites address", "", "Backdrop", "", "", "Line interrupt", "Mode 3", "Mode 4", "Scroll address", "", "Auto increment", "Plane size", "Window across", "Window down",
    "DMA length low", "DMA length high", "DMA source low", "DMA source middle", "DMA source high",
];

/// What the 68000 stopped for, by the number of its vector.
pub fn vector(v: u8) -> String {
    match v {
        0 | 1 => "Reset".into(),
        2 => "Bus error".into(),
        3 => "Address error".into(),
        4 => "Illegal instruction".into(),
        5 => "Division by zero".into(),
        6 => "CHK out of range".into(),
        7 => "TRAPV".into(),
        8 => "Privilege violation".into(),
        9 => "Trace".into(),
        10 => "Line A instruction".into(),
        11 => "Line F instruction".into(),
        24 => "Spurious interrupt".into(),
        26 => "External interrupt".into(),
        28 => "Line interrupt".into(),
        30 => "Vertical interrupt".into(),
        25..=31 => format!("Level {} interrupt", v - 24),
        32..=47 => format!("TRAP #{}", v - 32),
        _ => format!("Vector {v}"),
    }
}
