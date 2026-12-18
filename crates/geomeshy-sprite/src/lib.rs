//! Pixel-art canvas for small sprites (characters, props, icons).
//!
//! A [`Canvas`] is an RGBA grid where every pixel is either fully transparent or fully
//! opaque, so a sprite stays a hand-placed pixel drawing. Shapes take a [`Paint`]: one flat
//! color, or a 3-color ramp (light, mid, dark) that bands the shape with the light coming
//! from the top-left, the way pixel artists shade by hand. Colors are `0xRRGGBB`.

use std::io::BufWriter;
use std::path::Path;

pub mod anim;
pub mod palette;

pub use anim::{Anim, SpriteItem};

/// Default outline color (the deep navy used by the game art).
pub const INK: u32 = 0x181425;

pub fn unpack(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

pub fn pack(c: [u8; 3]) -> u32 {
    (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32
}

/// Blend `a` toward `b` by `t` (0..1).
pub fn mix(a: u32, b: u32, t: f64) -> u32 {
    let (a, b) = (unpack(a), unpack(b));
    let t = t.clamp(0.0, 1.0);
    let ch = |i: usize| (a[i] as f64 + (b[i] as f64 - a[i] as f64) * t).round() as u8;
    pack([ch(0), ch(1), ch(2)])
}

/// Multiply the channels by `k`.
pub fn scale(c: u32, k: f64) -> u32 {
    let f = |v: u8| (v as f64 * k).round().clamp(0.0, 255.0) as u8;
    let c = unpack(c);
    pack([f(c[0]), f(c[1]), f(c[2])])
}

/// Toward warm white.
pub fn lighten(c: u32, t: f64) -> u32 {
    mix(c, 0xfff1d6, t)
}

/// Toward a cool deep purple, so shadows shift hue instead of just going gray.
pub fn darken(c: u32, t: f64) -> u32 {
    mix(c, 0x1d1236, t)
}

/// Light, mid and dark tones of one color, with the hue shifted warm in the light and cool in
/// the shadow.
pub fn ramp(c: u32) -> [u32; 3] {
    [
        mix(c, 0xffe8b0, 0.36),
        c,
        mix(scale(c, 0.68), 0x2a2058, 0.2),
    ]
}

/// How a shape is filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    /// Make the pixels transparent.
    Erase,
    Flat(u32),
    /// Light, mid, dark: banded by position, light from the top-left.
    Ramp([u32; 3]),
}

impl Paint {
    /// The single color to use for lines and outlines (the mid tone of a ramp).
    pub fn flat(self) -> Option<u32> {
        match self {
            Paint::Erase => None,
            Paint::Flat(c) => Some(c),
            Paint::Ramp(r) => Some(r[1]),
        }
    }

    /// Color at a point of a shape, `u`/`v` in -1..1 across the shape (left/top is negative).
    fn at(self, u: f64, v: f64) -> [u8; 4] {
        match self {
            Paint::Erase => [0, 0, 0, 0],
            Paint::Flat(c) => opaque(c),
            Paint::Ramp(r) => {
                let d = 0.62 * u + 0.5 * v;
                let i = if d < -0.34 {
                    0
                } else if d > 0.30 {
                    2
                } else {
                    1
                };
                opaque(r[i])
            }
        }
    }
}

impl Paint {
    /// Color of a round surface whose normal is `(nx, ny, nz)` (z toward the viewer). The light
    /// comes from the top-left-front, and a ramp becomes light / mid / dark bands.
    pub fn lit(self, nx: f64, ny: f64, nz: f64) -> [u8; 4] {
        match self {
            Paint::Ramp(r) => {
                let i = -0.50 * nx - 0.58 * ny + 0.64 * nz;
                opaque(r[if i > 0.74 { 0 } else if i < 0.30 { 2 } else { 1 }])
            }
            other => other.at(0.0, 0.0),
        }
    }
}

fn opaque(c: u32) -> [u8; 4] {
    let [r, g, b] = unpack(c);
    [r, g, b, 255]
}

/// RGBA pixel grid, row-major. Alpha is 0 or 255.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 4]>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Canvas {
        Canvas {
            w,
            h,
            px: vec![[0; 4]; w * h],
        }
    }

    pub fn get(&self, x: i64, y: i64) -> Option<[u8; 4]> {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
            return None;
        }
        Some(self.px[y as usize * self.w + x as usize])
    }

    fn put(&mut self, x: i64, y: i64, p: [u8; 4]) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.px[y as usize * self.w + x as usize] = p;
        }
    }

    pub fn set(&mut self, x: i64, y: i64, p: Paint) {
        self.put(x, y, p.at(0.0, 0.0));
    }

    pub fn is_opaque(&self, x: i64, y: i64) -> bool {
        self.get(x, y).is_some_and(|p| p[3] > 0)
    }

    /// Filled rectangle of `w` x `h` pixels with its top-left pixel at `(x, y)`.
    pub fn rect(&mut self, x: i64, y: i64, w: i64, h: i64, p: Paint) {
        let (cx, cy) = (x as f64 + w as f64 / 2.0, y as f64 + h as f64 / 2.0);
        let (hx, hy) = ((w as f64 / 2.0).max(0.5), (h as f64 / 2.0).max(0.5));
        for yy in y..y + h {
            for xx in x..x + w {
                let (u, v) = ((xx as f64 + 0.5 - cx) / hx, (yy as f64 + 0.5 - cy) / hy);
                self.put(xx, yy, p.at(u, v));
            }
        }
    }

    /// Filled ellipse centered at `(cx, cy)` in pixel-corner coordinates: a pixel is inside when
    /// its center is. Half-integer centers give shapes that are symmetric on a pixel grid.
    pub fn ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, p: Paint) {
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        for y in (cy - ry).floor() as i64..=(cy + ry).ceil() as i64 {
            for x in (cx - rx).floor() as i64..=(cx + rx).ceil() as i64 {
                let (u, v) = ((x as f64 + 0.5 - cx) / rx, (y as f64 + 0.5 - cy) / ry);
                if u * u + v * v <= 1.0 {
                    self.put(x, y, p.at(u, v));
                }
            }
        }
    }

    /// Round, lit ellipsoid: like [`Canvas::ellipse`] but a ramp is shaded as a sphere would be.
    pub fn ball(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, p: Paint) {
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        for y in (cy - ry).floor() as i64..=(cy + ry).ceil() as i64 {
            for x in (cx - rx).floor() as i64..=(cx + rx).ceil() as i64 {
                let (u, v) = ((x as f64 + 0.5 - cx) / rx, (y as f64 + 0.5 - cy) / ry);
                let d = u * u + v * v;
                if d <= 1.0 {
                    self.put(x, y, p.lit(u, v, (1.0 - d).sqrt()));
                }
            }
        }
    }

    /// Round, lit, tapered limb from `(x0, y0)` (radius `r0`) to `(x1, y1)` (radius `r1`), with
    /// round ends. Used for arms, legs and any tube-like part.
    pub fn limb(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, r0: f64, r1: f64, p: Paint) {
        let (r0, r1) = (r0.max(0.0), r1.max(0.0));
        let rmax = r0.max(r1);
        if rmax <= 0.0 {
            return;
        }
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len2 = dx * dx + dy * dy;
        for y in (y0.min(y1) - rmax).floor() as i64..=(y0.max(y1) + rmax).ceil() as i64 {
            for x in (x0.min(x1) - rmax).floor() as i64..=(x0.max(x1) + rmax).ceil() as i64 {
                let (qx, qy) = (x as f64 + 0.5, y as f64 + 0.5);
                let t = if len2 > 0.0 { (((qx - x0) * dx + (qy - y0) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
                let (cx, cy) = (x0 + dx * t, y0 + dy * t);
                let r = r0 + (r1 - r0) * t;
                if r <= 0.0 {
                    continue;
                }
                let (ux, uy) = ((qx - cx) / r, (qy - cy) / r);
                let d = ux * ux + uy * uy;
                if d <= 1.0 {
                    self.put(x, y, p.lit(ux, uy, (1.0 - d).sqrt()));
                }
            }
        }
    }

    /// Filled polygon (even-odd), pixel centers as sample points.
    pub fn poly(&mut self, pts: &[(f64, f64)], p: Paint) {
        if pts.len() < 3 {
            return;
        }
        let min = |f: fn(&(f64, f64)) -> f64| pts.iter().map(f).fold(f64::INFINITY, f64::min);
        let max = |f: fn(&(f64, f64)) -> f64| pts.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
        let (x0, x1, y0, y1) = (min(|q| q.0), max(|q| q.0), min(|q| q.1), max(|q| q.1));
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (hx, hy) = (((x1 - x0) / 2.0).max(0.5), ((y1 - y0) / 2.0).max(0.5));
        for y in y0.floor() as i64..=y1.ceil() as i64 {
            for x in x0.floor() as i64..=x1.ceil() as i64 {
                let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
                let mut inside = false;
                let mut j = pts.len() - 1;
                for i in 0..pts.len() {
                    let (a, b) = (pts[i], pts[j]);
                    if (a.1 > fy) != (b.1 > fy) && fx < (b.0 - a.0) * (fy - a.1) / (b.1 - a.1) + a.0 {
                        inside = !inside;
                    }
                    j = i;
                }
                if inside {
                    self.put(x, y, p.at((fx - cx) / hx, (fy - cy) / hy));
                }
            }
        }
    }

    /// 1 px line (Bresenham).
    pub fn line(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, p: Paint) {
        let px = p.at(0.0, 0.0);
        let px = match p {
            Paint::Ramp(r) => opaque(r[1]),
            _ => px,
        };
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let (mut x, mut y, mut err) = (x0, y0, dx + dy);
        loop {
            self.put(x, y, px);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    /// Pixels outside the shape that touch it (4-neighbors).
    fn border(&self) -> Vec<(i64, i64)> {
        let mut out = Vec::new();
        for y in 0..self.h as i64 {
            for x in 0..self.w as i64 {
                if self.is_opaque(x, y) {
                    continue;
                }
                if [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .any(|(dx, dy)| self.is_opaque(x + dx, y + dy))
                {
                    out.push((x, y));
                }
            }
        }
        out
    }

    /// 1 px outline around everything drawn so far, in one color.
    pub fn outline(&mut self, ink: u32) {
        for (x, y) in self.border() {
            self.put(x, y, opaque(ink));
        }
    }

    /// 1 px outline tinted by the shape it touches: the average of the neighbors pushed toward
    /// `ink` by `amount` (0..1). Looks softer than a flat black line.
    pub fn outline_sel(&mut self, ink: u32, amount: f64) {
        let tints: Vec<(i64, i64, u32)> = self
            .border()
            .into_iter()
            .map(|(x, y)| {
                let (mut s, mut n) = ([0u32; 3], 0u32);
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if let Some(p) = self.get(x + dx, y + dy).filter(|p| p[3] > 0) {
                        for i in 0..3 {
                            s[i] += p[i] as u32;
                        }
                        n += 1;
                    }
                }
                let avg = pack([(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8]);
                (x, y, mix(avg, ink, amount))
            })
            .collect();
        for (x, y, c) in tints {
            self.put(x, y, opaque(c));
        }
    }

    /// Draw `src` on top at `(x, y)` (transparent pixels of `src` leave this one untouched).
    pub fn paste(&mut self, src: &Canvas, x: i64, y: i64) {
        for sy in 0..src.h {
            for sx in 0..src.w {
                let p = src.px[sy * src.w + sx];
                if p[3] > 0 {
                    self.put(x + sx as i64, y + sy as i64, p);
                }
            }
        }
    }

    pub fn mirror_x(&self) -> Canvas {
        let mut out = Canvas::new(self.w, self.h);
        for y in 0..self.h {
            for x in 0..self.w {
                out.px[y * self.w + (self.w - 1 - x)] = self.px[y * self.w + x];
            }
        }
        out
    }

    /// Same size, content moved by `(dx, dy)` and clipped.
    pub fn shift(&self, dx: i64, dy: i64) -> Canvas {
        let mut out = Canvas::new(self.w, self.h);
        out.paste(self, dx, dy);
        out
    }

    pub fn crop(&self, x: i64, y: i64, w: usize, h: usize) -> Canvas {
        let mut out = Canvas::new(w, h);
        for yy in 0..h as i64 {
            for xx in 0..w as i64 {
                if let Some(p) = self.get(x + xx, y + yy) {
                    out.px[yy as usize * w + xx as usize] = p;
                }
            }
        }
        out
    }

    /// Replace one color by another everywhere.
    pub fn recolor(&mut self, from: u32, to: u32) {
        let (f, t) = (opaque(from), opaque(to));
        for p in &mut self.px {
            if *p == f {
                *p = t;
            }
        }
    }

    /// Replace each color of `from` by the color at the same index in `to` (palette swap).
    /// Every pixel is matched against the original colors, so swaps can exchange colors.
    pub fn swap(&mut self, from: &[u32], to: &[u32]) {
        let pairs: Vec<([u8; 4], [u8; 4])> =
            from.iter().zip(to).map(|(a, b)| (opaque(*a), opaque(*b))).collect();
        for p in &mut self.px {
            if let Some((_, t)) = pairs.iter().find(|(f, _)| f == p) {
                *p = *t;
            }
        }
    }

    /// Snap every opaque pixel to the nearest color of `pal` (perceptual "redmean" distance).
    pub fn quantize(&mut self, pal: &[u32]) {
        if pal.is_empty() {
            return;
        }
        let cols: Vec<[u8; 3]> = pal.iter().map(|c| unpack(*c)).collect();
        for p in &mut self.px {
            if p[3] == 0 {
                continue;
            }
            let best = cols
                .iter()
                .min_by(|a, b| palette::distance(**a, [p[0], p[1], p[2]])
                    .total_cmp(&palette::distance(**b, [p[0], p[1], p[2]])))
                .copied()
                .unwrap_or([p[0], p[1], p[2]]);
            *p = [best[0], best[1], best[2], 255];
        }
    }

    /// Nearest-neighbor enlargement.
    pub fn zoom(&self, n: usize) -> Canvas {
        let n = n.max(1);
        let mut out = Canvas::new(self.w * n, self.h * n);
        for y in 0..out.h {
            for x in 0..out.w {
                out.px[y * out.w + x] = self.px[(y / n) * self.w + x / n];
            }
        }
        out
    }

    /// Opaque copy with `bg` behind the transparent pixels (for previews).
    pub fn on_background(&self, bg: u32) -> Canvas {
        let mut out = self.clone();
        for p in &mut out.px {
            if p[3] == 0 {
                *p = opaque(bg);
            }
        }
        out
    }

    /// Distinct opaque colors.
    pub fn colors(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self
            .px
            .iter()
            .filter(|p| p[3] > 0)
            .map(|p| pack([p[0], p[1], p[2]]))
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Grid of sprites; every cell is as large as the largest sprite, content top-left.
    pub fn sheet(rows: &[Vec<&Canvas>]) -> Canvas {
        let cw = rows.iter().flatten().map(|c| c.w).max().unwrap_or(1);
        let ch = rows.iter().flatten().map(|c| c.h).max().unwrap_or(1);
        let cols = rows.iter().map(Vec::len).max().unwrap_or(1);
        let mut out = Canvas::new(cw * cols, ch * rows.len().max(1));
        for (r, row) in rows.iter().enumerate() {
            for (c, spr) in row.iter().enumerate() {
                out.paste(spr, (c * cw) as i64, (r * ch) as i64);
            }
        }
        out
    }

    pub fn encode_png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(BufWriter::new(&mut out), self.w as u32, self.h as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut wr = enc.write_header().expect("png header");
            let data: Vec<u8> = self.px.iter().flatten().copied().collect();
            wr.write_image_data(&data).expect("png data");
        }
        out
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            if !d.as_os_str().is_empty() {
                std::fs::create_dir_all(d)?;
            }
        }
        std::fs::write(path, self.encode_png())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opaque_count(c: &Canvas) -> usize {
        c.px.iter().filter(|p| p[3] > 0).count()
    }

    #[test]
    fn rect_and_clipping() {
        let mut c = Canvas::new(8, 8);
        c.rect(2, 2, 3, 2, Paint::Flat(0xff0000));
        assert_eq!(opaque_count(&c), 6);
        assert_eq!(c.get(2, 2), Some([255, 0, 0, 255]));
        c.rect(6, 6, 5, 5, Paint::Flat(0x00ff00)); // runs off the canvas
        assert_eq!(opaque_count(&c), 6 + 4);
    }

    #[test]
    fn ellipse_is_symmetric_on_the_pixel_grid() {
        let mut c = Canvas::new(16, 16);
        c.ellipse(8.0, 8.0, 5.0, 4.0, Paint::Flat(0xffffff));
        assert_eq!(c, c.mirror_x());
        // a half-integer center fits an odd-width disc
        let mut d = Canvas::new(16, 16);
        d.ellipse(8.5, 8.5, 3.0, 3.0, Paint::Flat(0xffffff));
        assert!(d.is_opaque(8, 8) && !d.is_opaque(12, 8));
        // symmetric about pixel 8, so the canvas mirror (about 7.5) is the same disc one pixel left
        assert_eq!(d.mirror_x(), d.shift(-1, 0));
    }

    #[test]
    fn ramp_bands_light_top_left_dark_bottom_right() {
        let mut c = Canvas::new(12, 12);
        c.rect(0, 0, 12, 12, Paint::Ramp([0xff0000, 0x00ff00, 0x0000ff]));
        assert_eq!(c.get(0, 0), Some([255, 0, 0, 255]));
        assert_eq!(c.get(11, 11), Some([0, 0, 255, 255]));
        assert_eq!(c.get(6, 6), Some([0, 255, 0, 255]));
    }

    #[test]
    fn poly_fills_a_triangle() {
        let mut c = Canvas::new(10, 10);
        c.poly(&[(1.0, 1.0), (9.0, 1.0), (1.0, 9.0)], Paint::Flat(0x123456));
        assert!(c.is_opaque(2, 2) && !c.is_opaque(8, 8));
    }

    #[test]
    fn outline_wraps_the_shape_without_touching_it() {
        let mut c = Canvas::new(8, 8);
        c.rect(2, 2, 4, 4, Paint::Flat(0xffffff));
        let before = opaque_count(&c);
        c.outline(INK);
        assert_eq!(opaque_count(&c), before + 16); // 4 sides x 4 pixels, no corners
        assert_eq!(c.get(3, 3), Some([255, 255, 255, 255]));
        assert_eq!(c.get(3, 1), Some([0x18, 0x14, 0x25, 255]));
    }

    #[test]
    fn mirror_shift_sheet_and_zoom() {
        let mut c = Canvas::new(4, 4);
        c.set(0, 0, Paint::Flat(0xabcdef));
        assert!(c.mirror_x().is_opaque(3, 0));
        assert!(c.shift(1, 2).is_opaque(1, 2));
        let sheet = Canvas::sheet(&[vec![&c, &c], vec![&c]]);
        assert_eq!((sheet.w, sheet.h), (8, 8));
        assert!(sheet.is_opaque(4, 0) && sheet.is_opaque(0, 4) && !sheet.is_opaque(4, 4));
        assert_eq!(c.zoom(3).w, 12);
        assert_eq!(c.colors(), vec![0xabcdef]);
    }

    #[test]
    fn erase_makes_holes_and_ramp_shifts_hue() {
        let mut c = Canvas::new(6, 6);
        c.rect(0, 0, 6, 6, Paint::Flat(0xffffff));
        c.rect(2, 2, 2, 2, Paint::Erase);
        assert!(!c.is_opaque(2, 2) && c.is_opaque(1, 1));
        let [l, m, d] = ramp(0xa22633);
        assert_eq!(m, 0xa22633);
        assert!(unpack(l)[0] > unpack(m)[0] && unpack(d)[0] < unpack(m)[0]);
    }

    #[test]
    fn ball_and_limb_are_lit_from_the_top_left() {
        let r = ramp(0x40a050);
        let mut c = Canvas::new(16, 16);
        c.ball(8.0, 8.0, 6.0, 6.0, Paint::Ramp(r));
        assert_eq!(c.get(5, 5).map(|p| pack([p[0], p[1], p[2]])), Some(r[0]));
        assert_eq!(c.get(11, 11).map(|p| pack([p[0], p[1], p[2]])), Some(r[2]));
        assert!(c.get(0, 0).unwrap()[3] == 0);
        let mut l = Canvas::new(24, 8);
        l.limb(4.0, 4.0, 20.0, 4.0, 3.0, 2.0, Paint::Ramp(r));
        assert!(l.is_opaque(4, 4) && l.is_opaque(19, 4) && !l.is_opaque(12, 0));
        assert_eq!(l.get(12, 2).map(|p| pack([p[0], p[1], p[2]])), Some(r[0]));
        assert_eq!(l.get(12, 5).map(|p| pack([p[0], p[1], p[2]])), Some(r[2]));
        let mut d = Canvas::new(8, 8);
        d.limb(4.0, 4.0, 4.0, 4.0, 2.0, 2.0, Paint::Flat(0x112233));
        assert!(d.is_opaque(4, 4));
    }

    #[test]
    fn png_has_alpha() {
        let mut c = Canvas::new(2, 2);
        c.set(0, 0, Paint::Flat(0x102030));
        let bytes = c.encode_png();
        assert_eq!(&bytes[1..4], b"PNG");
    }

    #[test]
    fn swap_and_quantize() {
        let mut c = Canvas::new(3, 1);
        c.px = vec![[255, 0, 0, 255], [0, 0, 255, 255], [0, 0, 0, 0]];
        c.swap(&[0xff0000, 0x0000ff], &[0x0000ff, 0xff0000]);
        assert_eq!(c.px[0], [0, 0, 255, 255]);
        assert_eq!(c.px[1], [255, 0, 0, 255]);
        let mut q = Canvas::new(1, 1);
        q.px[0] = [250, 10, 70, 255];
        q.quantize(&palette::PICO8);
        assert_eq!(q.px[0], [255, 0, 77, 255]);
        assert_eq!(palette::named("Sweetie-16").map(|p| p.len()), Some(16));
        assert!(palette::gpl("x", &[0x123456]).contains(" 18  52  86\t123456"));
    }
}
