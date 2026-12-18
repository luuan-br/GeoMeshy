//! Particle effects for games. An [`Effect`] is a set of [`Emitter`]s whose parameters mirror
//! Godot's `ParticleProcessMaterial`, so the same description can be
//!
//! - simulated here, deterministically ([`Effect::sample`]), for previews;
//! - baked into a pixel-art flipbook sprite sheet ([`Effect::bake`]);
//! - exported as a Godot 4 scene with `GPUParticles3D` nodes ([`godot::scene`]).
//!
//! Units are meters and seconds; `y` is up. Angles are degrees, as in Godot.
//! Each particle keeps the same random draws every cycle, so a looping emitter repeats
//! exactly once per lifetime and its preview and flipbook loop without a seam.

use geomeshy_sprite::Canvas;

mod bake;
pub mod godot;
mod sim;

pub use bake::{Bake, View};
pub use sim::Particle;

/// Where new particles appear, relative to the emitter.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Point,
    /// Inside a sphere, or on its surface.
    Sphere { radius: f64, surface: bool },
    /// Inside a box of half-extents.
    Box { extents: [f64; 3] },
    /// A ring around the `y` axis, with a hole and a height.
    Ring { radius: f64, inner: f64, height: f64 },
}

/// How a particle's color combines with what is behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    Mix,
    Add,
}

/// Value over the particle's life, `t` from 0 (birth) to 1 (death). Linear between points.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve(pub Vec<(f64, f64)>);

impl Curve {
    pub fn constant(v: f64) -> Curve {
        Curve(vec![(0.0, v), (1.0, v)])
    }

    pub fn at(&self, t: f64) -> f64 {
        lerp_points(&self.0, t, |a, b, k| a + (b - a) * k).unwrap_or(1.0)
    }

    pub fn max(&self) -> f64 {
        self.0.iter().map(|p| p.1).fold(0.0, f64::max)
    }
}

/// Color over the particle's life: `(t, [r, g, b, a])`, channels 0..1.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient(pub Vec<(f64, [f64; 4])>);

impl Gradient {
    pub fn at(&self, t: f64) -> [f64; 4] {
        lerp_points(&self.0, t, |a, b, k| {
            let mut o = [0.0; 4];
            for i in 0..4 {
                o[i] = a[i] + (b[i] - a[i]) * k;
            }
            o
        })
        .unwrap_or([1.0; 4])
    }
}

fn lerp_points<T: Copy>(pts: &[(f64, T)], t: f64, mix: impl Fn(T, T, f64) -> T) -> Option<T> {
    let first = pts.first()?;
    if t <= first.0 {
        return Some(first.1);
    }
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= b.0 {
            let k = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 1.0 };
            return Some(mix(a.1, b.1, k));
        }
    }
    pts.last().map(|p| p.1)
}

/// One particle emitter. Ranges are `[min, max]`; each particle draws a value in between.
#[derive(Clone, Debug, PartialEq)]
pub struct Emitter {
    pub name: String,
    /// Particles alive per cycle.
    pub amount: usize,
    /// Seconds a particle lives (and the length of one emission cycle).
    pub lifetime: f64,
    /// Emit one cycle and stop.
    pub one_shot: bool,
    /// 0 spreads births over the cycle, 1 releases them all at once.
    pub explosiveness: f64,
    /// Shortens some lifetimes, 0..1 (Godot `lifetime_randomness`).
    pub lifetime_randomness: f64,
    pub shape: Shape,
    /// Emitter position.
    pub offset: [f64; 3],
    pub direction: [f64; 3],
    /// Cone half-angle around `direction`, degrees (180 = every direction).
    pub spread: f64,
    pub velocity: [f64; 2],
    pub gravity: [f64; 3],
    /// Speed lost per second.
    pub damping: [f64; 2],
    /// Acceleration away from the emitter (negative pulls in).
    pub radial_accel: [f64; 2],
    /// Starting rotation of the quad, degrees.
    pub angle: [f64; 2],
    /// Rotation speed, degrees per second.
    pub spin: [f64; 2],
    pub scale: [f64; 2],
    /// Quad size in meters at scale 1.
    pub size: f64,
    pub size_curve: Curve,
    pub color: Gradient,
    /// Pixel texture; frames laid out left to right, top to bottom. `None` uses a round dot.
    pub texture: Option<Canvas>,
    /// `[columns, rows]` of animation frames in the texture.
    pub frames: [usize; 2],
    /// Times the frame animation plays during one life.
    pub anim_speed: f64,
    pub blend: Blend,
    pub seed: u64,
}

impl Default for Emitter {
    fn default() -> Self {
        Emitter {
            name: "particulas".into(),
            amount: 24,
            lifetime: 1.0,
            one_shot: false,
            explosiveness: 0.0,
            lifetime_randomness: 0.0,
            shape: Shape::Point,
            offset: [0.0; 3],
            direction: [0.0, 1.0, 0.0],
            spread: 20.0,
            velocity: [1.0, 1.5],
            gravity: [0.0, -2.0, 0.0],
            damping: [0.0, 0.0],
            radial_accel: [0.0, 0.0],
            angle: [0.0, 0.0],
            spin: [0.0, 0.0],
            scale: [1.0, 1.0],
            size: 0.15,
            size_curve: Curve::constant(1.0),
            color: Gradient(vec![(0.0, [1.0; 4]), (1.0, [1.0, 1.0, 1.0, 0.0])]),
            texture: None,
            frames: [1, 1],
            anim_speed: 0.0,
            blend: Blend::Mix,
            seed: 1,
        }
    }
}

impl Emitter {
    /// The texture used for drawing (the default dot when none was given).
    pub fn texture_or_dot(&self) -> Canvas {
        self.texture.clone().unwrap_or_else(dot)
    }

    /// Seconds from the first birth to the last death of a one-shot emitter.
    pub fn one_shot_span(&self) -> f64 {
        self.lifetime * (2.0 - self.explosiveness.clamp(0.0, 1.0))
    }

    pub fn check(&self) -> Result<(), String> {
        let n = &self.name;
        if self.amount == 0 || self.amount > 20_000 {
            return Err(format!("{n}: amount must be 1..20000"));
        }
        if !(self.lifetime > 0.0 && self.lifetime <= 60.0) {
            return Err(format!("{n}: lifetime must be in (0, 60] seconds"));
        }
        if self.frames[0] == 0 || self.frames[1] == 0 {
            return Err(format!("{n}: frames must be at least [1, 1]"));
        }
        if let Some(t) = &self.texture {
            if t.w % self.frames[0] != 0 || t.h % self.frames[1] != 0 {
                return Err(format!(
                    "{n}: a {}x{} texture does not split into {}x{} frames",
                    t.w, t.h, self.frames[0], self.frames[1]
                ));
            }
        }
        if self.size <= 0.0 {
            return Err(format!("{n}: size must be positive"));
        }
        Ok(())
    }
}

/// A round 8x8 white dot, the default particle.
pub fn dot() -> Canvas {
    let mut c = Canvas::new(8, 8);
    for y in 0..8 {
        for x in 0..8 {
            let (dx, dy) = (x as f64 - 3.5, y as f64 - 3.5);
            if dx * dx + dy * dy <= 13.0 {
                c.px[y * 8 + x] = [255, 255, 255, 255];
            }
        }
    }
    c
}

/// A named group of emitters, plus how to bake it into a flipbook.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub name: String,
    pub emitters: Vec<Emitter>,
    pub bake: Bake,
}

impl Effect {
    pub fn new(name: &str, emitters: Vec<Emitter>) -> Effect {
        Effect { name: name.into(), emitters, bake: Bake::default() }
    }

    pub fn check(&self) -> Result<(), String> {
        if self.emitters.is_empty() {
            return Err("the effect has no emitters".into());
        }
        self.emitters.iter().try_for_each(Emitter::check)
    }

    /// True when no emitter loops: the effect plays once.
    pub fn one_shot(&self) -> bool {
        self.emitters.iter().all(|e| e.one_shot)
    }

    /// Length of one full play. A one-shot effect lasts until its last particle dies. A
    /// looping effect lasts one loop: the shortest multiple (up to 8) of the longest lifetime
    /// that every looping lifetime divides, so the loop has no seam; when there is none, the
    /// longest lifetime.
    pub fn duration(&self) -> f64 {
        if self.one_shot() {
            return self.emitters.iter().map(Emitter::one_shot_span).fold(0.0, f64::max);
        }
        let lives: Vec<f64> =
            self.emitters.iter().filter(|e| !e.one_shot).map(|e| e.lifetime).collect();
        let longest = lives.iter().copied().fold(0.0, f64::max);
        (1..=8)
            .map(|k| longest * k as f64)
            .find(|d| lives.iter().all(|l| ((d / l) - (d / l).round()).abs() < 1e-3))
            .unwrap_or(longest)
    }

    /// Live particles of every emitter at `t` seconds into the play. Looping emitters
    /// have been running forever, so the first frame already shows a full cloud.
    pub fn sample(&self, t: f64) -> Vec<Vec<Particle>> {
        self.emitters
            .iter()
            .enumerate()
            .map(|(i, e)| sim::sample(e, i as u64, t))
            .collect()
    }

    /// Preview data: `fps * duration` frames; per frame and emitter, the particle count
    /// followed by 10 floats per particle (x, y, z, size, angle in radians, r, g, b, a, frame).
    pub fn preview(&self, fps: f64) -> (usize, Vec<f32>) {
        let n = ((self.duration() * fps).round() as usize).clamp(1, 600);
        let mut out = Vec::new();
        for k in 0..n {
            for ps in self.sample(k as f64 / fps) {
                out.push(ps.len() as f32);
                for p in ps {
                    out.extend_from_slice(&[
                        p.pos[0] as f32,
                        p.pos[1] as f32,
                        p.pos[2] as f32,
                        p.size as f32,
                        p.angle.to_radians() as f32,
                        p.color[0] as f32,
                        p.color[1] as f32,
                        p.color[2] as f32,
                        p.color[3] as f32,
                        p.frame as f32,
                    ]);
                }
            }
        }
        (n, out)
    }

    /// Smallest box holding every particle over one play: `(min, max)`.
    pub fn bounds(&self) -> ([f64; 3], [f64; 3]) {
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        let d = self.duration();
        for k in 0..48 {
            for ps in self.sample(d * k as f64 / 48.0) {
                for p in ps {
                    for i in 0..3 {
                        lo[i] = lo[i].min(p.pos[i] - p.size / 2.0);
                        hi[i] = hi[i].max(p.pos[i] + p.size / 2.0);
                    }
                }
            }
        }
        if lo[0] > hi[0] {
            return ([-0.5; 3], [0.5; 3]);
        }
        (lo, hi)
    }
}

#[cfg(test)]
mod tests;
