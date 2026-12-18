//! Deterministic particle simulation. A particle's random draws depend only on the seed,
//! the emitter index and the particle index, never on the cycle, so loops repeat exactly.

use crate::{Emitter, Shape};

/// A live particle at one instant.
#[derive(Clone, Debug, PartialEq)]
pub struct Particle {
    pub pos: [f64; 3],
    /// Quad side in meters.
    pub size: f64,
    /// Degrees.
    pub angle: f64,
    pub color: [f64; 4],
    pub frame: usize,
    /// 0 at birth, 1 at death.
    pub life: f64,
}

/// Uniform draw in `[0, 1)` for draw number `k` of particle `i`.
pub(crate) fn rnd(seed: u64, emitter: u64, i: u64, k: u64) -> f64 {
    let mut z = seed
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(emitter.wrapping_mul(0xD1B5_4A32_D192_ED03))
        .wrapping_add(i.wrapping_mul(0x94D0_49BB_1331_11EB))
        .wrapping_add(k.wrapping_mul(0xBF58_476D_1CE4_E5B9));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

fn range(r: [f64; 2], u: f64) -> f64 {
    r[0] + (r[1] - r[0]) * u
}

fn norm(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l < 1e-12 {
        [0.0, 1.0, 0.0]
    } else {
        [v[0] / l, v[1] / l, v[2] / l]
    }
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// A direction inside a cone of half-angle `spread` degrees around `dir`.
fn cone(dir: [f64; 3], spread: f64, u: f64, v: f64) -> [f64; 3] {
    let d = norm(dir);
    let cos_max = spread.clamp(0.0, 180.0).to_radians().cos();
    let c = 1.0 - u * (1.0 - cos_max);
    let s = (1.0 - c * c).max(0.0).sqrt();
    let phi = v * std::f64::consts::TAU;
    let helper = if d[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let a = norm(cross(d, helper));
    let b = cross(d, a);
    let (sp, cp) = phi.sin_cos();
    [
        d[0] * c + (a[0] * cp + b[0] * sp) * s,
        d[1] * c + (a[1] * cp + b[1] * sp) * s,
        d[2] * c + (a[2] * cp + b[2] * sp) * s,
    ]
}

fn birth_pos(shape: &Shape, r: impl Fn(u64) -> f64) -> [f64; 3] {
    match *shape {
        Shape::Point => [0.0; 3],
        Shape::Sphere { radius, surface } => {
            let d = cone([0.0, 1.0, 0.0], 180.0, r(1), r(2));
            let k = if surface { radius } else { radius * r(3).cbrt() };
            [d[0] * k, d[1] * k, d[2] * k]
        }
        Shape::Box { extents: e } => [
            (r(1) * 2.0 - 1.0) * e[0],
            (r(2) * 2.0 - 1.0) * e[1],
            (r(3) * 2.0 - 1.0) * e[2],
        ],
        Shape::Ring { radius, inner, height } => {
            let a = r(1) * std::f64::consts::TAU;
            let lo = inner.min(radius);
            let k = (lo * lo + r(2) * (radius * radius - lo * lo)).sqrt();
            [a.cos() * k, (r(3) - 0.5) * height, a.sin() * k]
        }
    }
}

/// Particles of emitter `e` (index `ei`) alive at time `t`.
pub fn sample(e: &Emitter, ei: u64, t: f64) -> Vec<Particle> {
    let l = e.lifetime;
    let n = e.amount;
    let mut out = Vec::new();
    for i in 0..n {
        let r = |k: u64| rnd(e.seed, ei, i as u64, k);
        let born = i as f64 / n as f64 * l * (1.0 - e.explosiveness.clamp(0.0, 1.0));
        let life = l * (1.0 - e.lifetime_randomness.clamp(0.0, 1.0) * r(0));
        let age = if e.one_shot { t - born } else { (t - born).rem_euclid(l) };
        if age < 0.0 || age >= life {
            continue;
        }
        out.push(particle(e, &r, age, life));
    }
    out
}

fn particle(e: &Emitter, r: &impl Fn(u64) -> f64, age: f64, life: f64) -> Particle {
    let p0 = birth_pos(&e.shape, |k| r(k));
    let dir = cone(e.direction, e.spread, r(4), r(5));
    let speed = range(e.velocity, r(6));
    let damp = range(e.damping, r(7));
    let radial = range(e.radial_accel, r(8));
    let g = e.gravity;
    let mut p = p0;
    let mut v = [dir[0] * speed, dir[1] * speed, dir[2] * speed];
    if damp == 0.0 && radial == 0.0 {
        for i in 0..3 {
            p[i] = p0[i] + v[i] * age + 0.5 * g[i] * age * age;
        }
    } else {
        let steps = ((age * 120.0).ceil() as usize).max(1);
        let h = age / steps as f64;
        for _ in 0..steps {
            let out = norm(p);
            let away = if p == [0.0; 3] { [0.0; 3] } else { out };
            for i in 0..3 {
                v[i] += (g[i] + away[i] * radial) * h;
            }
            let sp = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            if sp > 1e-12 && damp > 0.0 {
                let k = (sp - damp * h).max(0.0) / sp;
                for x in v.iter_mut() {
                    *x *= k;
                }
            }
            for i in 0..3 {
                p[i] += v[i] * h;
            }
        }
    }
    let f = (age / life).clamp(0.0, 1.0);
    let frames = e.frames[0] * e.frames[1];
    let frame = if frames <= 1 {
        0
    } else if e.anim_speed > 0.0 {
        ((f * e.anim_speed * frames as f64).floor() as usize) % frames
    } else {
        ((r(12) * frames as f64) as usize).min(frames - 1)
    };
    Particle {
        pos: [p[0] + e.offset[0], p[1] + e.offset[1], p[2] + e.offset[2]],
        size: e.size * range(e.scale, r(11)) * e.size_curve.at(f).max(0.0),
        angle: range(e.angle, r(9)) + range(e.spin, r(10)) * age,
        color: e.color.at(f),
        frame,
        life: f,
    }
}
