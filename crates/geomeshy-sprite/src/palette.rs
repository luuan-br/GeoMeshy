//! Palettes: perceptual color distance, a few well-known pixel-art palettes, and export as
//! a GIMP/Aseprite `.gpl` file or a 1-pixel-per-color PNG strip.

use crate::{unpack, Canvas};

/// PICO-8 fantasy console palette.
pub const PICO8: [u32; 16] = [
    0x000000, 0x1d2b53, 0x7e2553, 0x008751, 0xab5236, 0x5f574f, 0xc2c3c7, 0xfff1e8, 0xff004d,
    0xffa300, 0xffec27, 0x00e436, 0x29adff, 0x83769c, 0xff77a8, 0xffccaa,
];

/// Sweetie 16 by GrafxKid.
pub const SWEETIE16: [u32; 16] = [
    0x1a1c2c, 0x5d275d, 0xb13e53, 0xef7d57, 0xffcd75, 0xa7f070, 0x38b764, 0x257179, 0x29366f,
    0x3b5dc9, 0x41a6f6, 0x73eff7, 0xf4f4f4, 0x94b0c2, 0x566c86, 0x333c57,
];

/// A named palette: `pico8` or `sweetie16`.
pub fn named(name: &str) -> Option<&'static [u32]> {
    match name.to_ascii_lowercase().replace(['-', '_', ' '], "").as_str() {
        "pico8" => Some(&PICO8),
        "sweetie16" => Some(&SWEETIE16),
        _ => None,
    }
}

/// "Redmean" RGB distance: cheap and closer to how the eye compares colors than plain RGB.
pub fn distance(a: [u8; 3], b: [u8; 3]) -> f64 {
    let rm = (a[0] as f64 + b[0] as f64) / 2.0;
    let (dr, dg, db) = (a[0] as f64 - b[0] as f64, a[1] as f64 - b[1] as f64, a[2] as f64 - b[2] as f64);
    ((2.0 + rm / 256.0) * dr * dr + 4.0 * dg * dg + (2.0 + (255.0 - rm) / 256.0) * db * db).sqrt()
}

fn luma(c: u32) -> f64 {
    let [r, g, b] = unpack(c);
    0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64
}

/// Distinct colors of several sprites, dark to light.
pub fn of(sprites: &[&Canvas]) -> Vec<u32> {
    let mut v: Vec<u32> = sprites.iter().flat_map(|c| c.colors()).collect();
    v.sort_unstable();
    v.dedup();
    v.sort_by(|a, b| luma(*a).total_cmp(&luma(*b)));
    v
}

/// GIMP palette text (also read by Aseprite and Krita).
pub fn gpl(name: &str, colors: &[u32]) -> String {
    let mut s = format!("GIMP Palette\nName: {name}\nColumns: 8\n#\n");
    for c in colors {
        let [r, g, b] = unpack(*c);
        s.push_str(&format!("{r:3} {g:3} {b:3}\t{c:06x}\n"));
    }
    s
}

/// One pixel per color, left to right.
pub fn strip(colors: &[u32]) -> Canvas {
    let mut c = Canvas::new(colors.len().max(1), 1);
    for (i, col) in colors.iter().enumerate() {
        let [r, g, b] = unpack(*col);
        c.px[i] = [r, g, b, 255];
    }
    c
}
