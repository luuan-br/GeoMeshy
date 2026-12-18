//! Flipbook baking: draws the simulation into a sprite sheet with an orthographic camera,
//! nearest-pixel sampling and (by default) dithered 1-bit alpha, to sit next to pixel sprites.

use geomeshy_sprite::Canvas;

use crate::{Blend, Effect};

/// Camera for the flipbook.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    /// Looking along -z: x right, y up.
    Front,
    /// Tilted like the HD-2D sprites (camera 25° above the horizon).
    Hd2d,
    /// Straight down: x right, z down the image.
    Top,
}

impl View {
    fn tilt(self) -> f64 {
        match self {
            View::Front => 0.0,
            View::Hd2d => 0.44,
            View::Top => std::f64::consts::FRAC_PI_2,
        }
    }

    pub fn parse(s: &str) -> Option<View> {
        match s {
            "front" | "frente" => Some(View::Front),
            "hd2d" => Some(View::Hd2d),
            "top" | "cima" => Some(View::Top),
            _ => None,
        }
    }
}

/// Flipbook settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Bake {
    pub frames: usize,
    /// Frame size in pixels.
    pub size: [usize; 2],
    /// Pixels per meter.
    pub ppm: f64,
    pub view: View,
    /// Where the effect origin lands in the frame, as a fraction of its size.
    pub anchor: [f64; 2],
    /// Frames per row of the sheet (0 = all in one row).
    pub columns: usize,
    /// Dithered on/off alpha (pixel art) instead of smooth alpha.
    pub dither: bool,
}

impl Default for Bake {
    fn default() -> Self {
        Bake {
            frames: 8,
            size: [64, 64],
            ppm: 1.0 / 0.0375, // same pixel density as the HD-2D sprites (48 px = 1.8 m)
            view: View::Hd2d,
            anchor: [0.5, 0.75],
            columns: 0,
            dither: true,
        }
    }
}

const BAYER: [[f64; 4]; 4] = [
    [0.0, 8.0, 2.0, 10.0],
    [12.0, 4.0, 14.0, 6.0],
    [3.0, 11.0, 1.0, 9.0],
    [15.0, 7.0, 13.0, 5.0],
];

impl Effect {
    /// The flipbook: `bake.frames` frames spread over one play, left to right then down.
    pub fn bake(&self) -> Canvas {
        let b = &self.bake;
        let n = b.frames.clamp(1, 256);
        let cols = if b.columns == 0 { n } else { b.columns.min(n) };
        let rows = n.div_ceil(cols);
        let [fw, fh] = b.size;
        let mut sheet = Canvas::new(fw * cols, fh * rows);
        let d = self.duration();
        for k in 0..n {
            let f = self.frame(d * k as f64 / n as f64);
            sheet.paste(&f, ((k % cols) * fw) as i64, ((k / cols) * fh) as i64);
        }
        sheet
    }

    /// One flipbook frame at time `t`.
    pub fn frame(&self, t: f64) -> Canvas {
        let b = &self.bake;
        let [fw, fh] = b.size;
        let (st, ct) = b.view.tilt().sin_cos();
        let (ox, oy) = (b.anchor[0] * fw as f64, b.anchor[1] * fh as f64);
        // premultiplied RGBA
        let mut buf = vec![[0.0f64; 4]; fw * fh];
        let mut draws = vec![];
        for (ei, ps) in self.sample(t).into_iter().enumerate() {
            for p in ps {
                let [x, y, z] = p.pos;
                let sx = ox + x * b.ppm;
                let sy = oy - (y * ct - z * st) * b.ppm;
                let depth = z * ct + y * st;
                draws.push((depth, ei, sx, sy, p));
            }
        }
        draws.sort_by(|a, b| a.0.total_cmp(&b.0));
        let textures: Vec<Canvas> = self.emitters.iter().map(|e| e.texture_or_dot()).collect();
        for (_, ei, sx, sy, p) in draws {
            let e = &self.emitters[ei];
            let tex = &textures[ei];
            let (tw, th) = (tex.w / e.frames[0], tex.h / e.frames[1]);
            let (tx0, ty0) = ((p.frame % e.frames[0]) * tw, (p.frame / e.frames[0]) * th);
            let side = (p.size * b.ppm).max(1.0);
            let half = side / 2.0;
            let (sa, ca) = p.angle.to_radians().sin_cos();
            let reach = half * std::f64::consts::SQRT_2;
            let (x0, x1) = ((sx - reach).floor() as i64, (sx + reach).ceil() as i64);
            let (y0, y1) = ((sy - reach).floor() as i64, (sy + reach).ceil() as i64);
            for py in y0.max(0)..y1.min(fh as i64) {
                for px in x0.max(0)..x1.min(fw as i64) {
                    let (dx, dy) = (px as f64 + 0.5 - sx, py as f64 + 0.5 - sy);
                    // rotate back into the quad (counter-clockwise angle on screen)
                    let (lx, ly) = (dx * ca - dy * sa, dx * sa + dy * ca);
                    let (u, v) = (lx / side + 0.5, ly / side + 0.5);
                    if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                        continue;
                    }
                    let texel = tex.px[(ty0 + (v * th as f64) as usize) * tex.w
                        + tx0
                        + (u * tw as f64) as usize];
                    let a = texel[3] as f64 / 255.0 * p.color[3];
                    if a <= 0.0 {
                        continue;
                    }
                    let c = [
                        texel[0] as f64 / 255.0 * p.color[0],
                        texel[1] as f64 / 255.0 * p.color[1],
                        texel[2] as f64 / 255.0 * p.color[2],
                    ];
                    let dst = &mut buf[py as usize * fw + px as usize];
                    match e.blend {
                        Blend::Mix => {
                            for i in 0..3 {
                                dst[i] = c[i] * a + dst[i] * (1.0 - a);
                            }
                            dst[3] = a + dst[3] * (1.0 - a);
                        }
                        Blend::Add => {
                            for i in 0..3 {
                                dst[i] += c[i] * a;
                            }
                            dst[3] = (dst[3] + a).min(1.0);
                        }
                    }
                }
            }
        }
        let mut out = Canvas::new(fw, fh);
        for (i, v) in buf.iter().enumerate() {
            let a = v[3].min(1.0);
            if a <= 0.0 {
                continue;
            }
            let (x, y) = (i % fw, i / fw);
            let alpha = if b.dither {
                if a * 16.0 > BAYER[y % 4][x % 4] + 0.5 { 255 } else { 0 }
            } else {
                (a * 255.0).round() as u8
            };
            if alpha == 0 {
                continue;
            }
            let ch = |k: usize| ((v[k] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
            out.px[i] = [ch(0), ch(1), ch(2), alpha];
        }
        out
    }
}
