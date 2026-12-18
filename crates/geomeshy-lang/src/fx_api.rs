//! Particle-effect script API. A file whose `fn build()` returns an emitter, a list of
//! emitters or an `effect(...)` is a particle effect (`geomeshy fx`, the desktop app).
//!
//! ```rhai
//! fn build() {
//!     let brilho = sprite(4, 4);
//!     brilho.rect(1, 0, 2, 4, 0xffffff);
//!     brilho.rect(0, 1, 4, 2, 0xffffff);
//!     effect("faisca", [
//!         particles(#{ name: "faiscas", amount: 40, lifetime: 0.6, spread: 35,
//!                      velocity: [2, 4], gravity: [0, -9, 0], size: 0.12,
//!                      size_curve: [[0, 1], [1, 0.2]],
//!                      color: [[0, 0xfff2b0, 1], [0.6, 0xffc45c, 1], [1, 0xe86c4a, 0]],
//!                      texture: brilho, blend: "add" }),
//!     ], #{ frames: 8, size: 64, ppm: 32, view: "hd2d" })
//! }
//! ```
//!
//! Every key is optional; ranges are a number or `[min, max]`. Colors are `0xRRGGBB` or a
//! list of stops `[t, 0xRRGGBB, alpha]`. `e.copy(#{...})` copies an emitter with changes.

use rhai::{Array, Dynamic, Engine, EvalAltResult, Map, INT};

use geomeshy_fx::{Bake, Blend, Curve, Effect, Emitter, Gradient, Shape, View};

use crate::api::{num, pt};
use crate::sprite_api::Sprite;

type Res<T> = Result<T, Box<EvalAltResult>>;

fn err<T>(msg: impl Into<String>) -> Res<T> {
    Err(msg.into().into())
}

const KEYS: &[&str] = &[
    "name", "amount", "lifetime", "one_shot", "explosiveness", "lifetime_random", "shape",
    "radius", "inner", "height", "extents", "offset", "direction", "spread", "velocity",
    "gravity", "damping", "radial", "angle", "spin", "scale", "size", "size_curve", "color",
    "texture", "frames", "anim_speed", "blend", "seed",
];

fn pair(d: &Dynamic, key: &str) -> Res<[f64; 2]> {
    if let Some(a) = d.read_lock::<Array>() {
        if a.len() == 2 {
            return Ok([num(&a[0])?, num(&a[1])?]);
        }
        return err(format!("{key}: give a number or [min, max]"));
    }
    let x = num(d).map_err(|_| format!("{key}: give a number or [min, max]"))?;
    Ok([x, x])
}

fn v3(d: &Dynamic, key: &str) -> Res<[f64; 3]> {
    let p = pt(d).map_err(|_| format!("{key}: give [x, y, z]"))?;
    Ok([p.x, p.y, p.z])
}

fn rgb(c: INT) -> [f64; 3] {
    let c = c as u32;
    [((c >> 16) & 255) as f64 / 255.0, ((c >> 8) & 255) as f64 / 255.0, (c & 255) as f64 / 255.0]
}

fn gradient(d: &Dynamic) -> Res<Gradient> {
    if let Ok(c) = d.as_int() {
        let [r, g, b] = rgb(c);
        return Ok(Gradient(vec![(0.0, [r, g, b, 1.0]), (1.0, [r, g, b, 1.0])]));
    }
    let bad = || "color: give 0xRRGGBB or stops [[t, 0xRRGGBB, alpha], ...]".to_string();
    let a = d.read_lock::<Array>().ok_or_else(bad)?;
    let mut stops = vec![];
    for s in a.iter() {
        let s = s.read_lock::<Array>().ok_or_else(bad)?;
        if s.len() < 2 || s.len() > 3 {
            return err(bad());
        }
        let t = num(&s[0])?;
        let [r, g, b] = rgb(s[1].as_int().map_err(|_| bad())?);
        let alpha = if s.len() == 3 { num(&s[2])? } else { 1.0 };
        stops.push((t, [r, g, b, alpha]));
    }
    if stops.is_empty() {
        return err(bad());
    }
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(Gradient(stops))
}

fn curve(d: &Dynamic) -> Res<Curve> {
    if let Ok(x) = num(d) {
        return Ok(Curve::constant(x));
    }
    let bad = || "size_curve: give a number or points [[t, value], ...]".to_string();
    let a = d.read_lock::<Array>().ok_or_else(bad)?;
    let mut pts = vec![];
    for p in a.iter() {
        let p = p.read_lock::<Array>().ok_or_else(bad)?;
        if p.len() != 2 {
            return err(bad());
        }
        pts.push((num(&p[0])?, num(&p[1])?));
    }
    if pts.is_empty() {
        return err(bad());
    }
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(Curve(pts))
}

fn int(d: &Dynamic, key: &str) -> Res<i64> {
    let x = num(d).map_err(|_| format!("{key}: give a whole number"))?;
    Ok(x.round() as i64)
}

/// Apply the keys of `m` to `e`.
fn apply(e: &mut Emitter, m: &Map) -> Res<()> {
    let mut radius = None;
    let mut inner = None;
    let mut height = None;
    let mut extents = None;
    let mut shape = None;
    for (k, v) in m {
        let key = k.as_str();
        match key {
            "name" => e.name = v.clone().into_string().map_err(|_| "name: give a text")?,
            "amount" => e.amount = int(v, key)?.max(0) as usize,
            "lifetime" => e.lifetime = num(v)?,
            "one_shot" => e.one_shot = v.as_bool().map_err(|_| "one_shot: true or false")?,
            "explosiveness" => e.explosiveness = num(v)?,
            "lifetime_random" => e.lifetime_randomness = num(v)?,
            "shape" => shape = Some(v.clone().into_string().map_err(|_| "shape: give a text")?),
            "radius" => radius = Some(num(v)?),
            "inner" => inner = Some(num(v)?),
            "height" => height = Some(num(v)?),
            "extents" => extents = Some(v3(v, key)?),
            "offset" => e.offset = v3(v, key)?,
            "direction" => e.direction = v3(v, key)?,
            "spread" => e.spread = num(v)?,
            "velocity" => e.velocity = pair(v, key)?,
            "gravity" => {
                e.gravity = match num(v) {
                    Ok(g) => [0.0, -g, 0.0],
                    Err(_) => v3(v, key)?,
                }
            }
            "damping" => e.damping = pair(v, key)?,
            "radial" => e.radial_accel = pair(v, key)?,
            "angle" => e.angle = pair(v, key)?,
            "spin" => e.spin = pair(v, key)?,
            "scale" => e.scale = pair(v, key)?,
            "size" => e.size = num(v)?,
            "size_curve" => e.size_curve = curve(v)?,
            "color" => e.color = gradient(v)?,
            "texture" => {
                let s = v.clone().try_cast::<Sprite>().ok_or("texture: give a sprite")?;
                e.texture = Some(s.0.borrow().clone());
            }
            "frames" => {
                let [c, r] = pair(v, key)?;
                e.frames = [c.round().max(1.0) as usize, r.round().max(1.0) as usize];
            }
            "anim_speed" => e.anim_speed = num(v)?,
            "blend" => {
                e.blend = match v.clone().into_string().unwrap_or_default().as_str() {
                    "mix" => Blend::Mix,
                    "add" => Blend::Add,
                    _ => return err("blend: \"mix\" or \"add\""),
                }
            }
            "seed" => e.seed = int(v, key)? as u64,
            other => {
                return err(format!("particles: unknown key `{other}`. Keys: {}", KEYS.join(", ")))
            }
        }
    }
    let r = radius.unwrap_or(match e.shape {
        Shape::Sphere { radius, .. } | Shape::Ring { radius, .. } => radius,
        _ => 0.25,
    });
    if let Some(s) = shape {
        e.shape = match s.as_str() {
            "point" => Shape::Point,
            "sphere" => Shape::Sphere { radius: r, surface: false },
            "sphere_surface" => Shape::Sphere { radius: r, surface: true },
            "box" => Shape::Box { extents: extents.unwrap_or([r; 3]) },
            "ring" => Shape::Ring { radius: r, inner: inner.unwrap_or(0.0), height: height.unwrap_or(0.0) },
            _ => return err("shape: point, sphere, sphere_surface, box or ring"),
        };
    } else {
        match &mut e.shape {
            Shape::Sphere { radius, .. } => *radius = r,
            Shape::Box { extents: x } => *x = extents.unwrap_or(*x),
            Shape::Ring { radius, inner: i, height: h } => {
                *radius = r;
                *i = inner.unwrap_or(*i);
                *h = height.unwrap_or(*h);
            }
            Shape::Point => {}
        }
    }
    e.check().map_err(|m| m.into())
}

fn particles(m: Map) -> Res<Emitter> {
    let mut e = Emitter::default();
    apply(&mut e, &m)?;
    Ok(e)
}

fn bake(m: &Map) -> Res<Bake> {
    let mut b = Bake::default();
    for (k, v) in m {
        let key = k.as_str();
        match key {
            "frames" => b.frames = int(v, key)?.clamp(1, 256) as usize,
            "size" => {
                let [w, h] = pair(v, key)?;
                b.size = [w.round().clamp(4.0, 1024.0) as usize, h.round().clamp(4.0, 1024.0) as usize];
            }
            "ppm" => b.ppm = num(v)?,
            "view" => {
                let s = v.clone().into_string().unwrap_or_default();
                b.view = View::parse(&s).ok_or("view: \"hd2d\", \"front\" or \"top\"")?;
            }
            "anchor" => b.anchor = pair(v, key)?,
            "columns" => b.columns = int(v, key)?.max(0) as usize,
            "dither" => b.dither = v.as_bool().map_err(|_| "dither: true or false")?,
            other => {
                return err(format!(
                    "flipbook: unknown key `{other}`. Keys: frames, size, ppm, view, anchor, columns, dither"
                ))
            }
        }
    }
    Ok(b)
}

fn emitters(list: &Array) -> Res<Vec<Emitter>> {
    list.iter()
        .map(|d| d.clone().try_cast::<Emitter>().ok_or_else(|| "effect: the list must hold particles(...)".into()))
        .collect()
}

fn effect(name: &str, list: Array, b: Option<Map>) -> Res<Effect> {
    let mut fx = Effect::new(name, emitters(&list)?);
    // distinct seeds so copies made with .copy() do not move in lockstep
    for (i, e) in fx.emitters.iter_mut().enumerate() {
        e.seed = e.seed.wrapping_add(i as u64 * 7919);
    }
    if let Some(m) = b {
        fx.bake = bake(&m)?;
    }
    // an effect with no emitters yet is allowed while it is being written; export refuses it
    if !fx.emitters.is_empty() {
        fx.check()?;
    }
    Ok(fx)
}

/// Turn what `build()` returned into an effect, if it is one.
pub fn collect(d: &Dynamic, name: &str) -> Option<Result<Effect, String>> {
    if let Some(fx) = d.clone().try_cast::<Effect>() {
        return Some(Ok(fx));
    }
    if let Some(e) = d.clone().try_cast::<Emitter>() {
        return Some(Ok(Effect::new(name, vec![e])));
    }
    let a = d.read_lock::<Array>()?;
    if a.is_empty() || !a.iter().all(|x| x.is::<Emitter>()) {
        return None;
    }
    Some(effect(name, a.clone(), None).map_err(|e| e.to_string()))
}

pub fn register(e: &mut Engine) {
    e.register_type_with_name::<Emitter>("Particles")
        .register_type_with_name::<Effect>("Effect")
        .register_fn("particles", particles)
        .register_fn("particles", || Emitter::default())
        .register_fn("copy", |e: &mut Emitter, m: Map| -> Res<Emitter> {
            let mut c = e.clone();
            apply(&mut c, &m)?;
            Ok(c)
        })
        .register_fn("effect", |name: &str, list: Array| effect(name, list, None))
        .register_fn("effect", |name: &str, list: Array, b: Map| effect(name, list, Some(b)))
        .register_get("name", |e: &mut Emitter| e.name.clone())
        .register_get("amount", |e: &mut Emitter| e.amount as INT)
        .register_get("lifetime", |e: &mut Emitter| e.lifetime)
        .register_fn("to_string", |e: &mut Emitter| format!("Particles({}, {} x {}s)", e.name, e.amount, e.lifetime))
        .register_fn("to_string", |f: &mut Effect| format!("Effect({}, {} emitters)", f.name, f.emitters.len()));
}
