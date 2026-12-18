//! Pixel-sprite script API. A sprite file defines `fn build()` returning one `Sprite`, a map of
//! name -> sprite, or a list of sprites; `geomeshy sprite` saves each as a PNG.
//!
//! ```rhai
//! fn build() {
//!     let s = sprite(32, 32);
//!     s.ellipse(16, 12, 7, 6.5, ramp(0xf5c49c));   // skin, banded light -> dark
//!     s.rect(12, 20, 8, 7, 0x2456a8);              // flat color
//!     s.px(14, 11, 0x181425);                      // one pixel
//!     s.outline_sel(0.7);                          // tinted 1 px outline
//!     s
//! }
//! ```
//!
//! Colors are `0xRRGGBB` ints; a 3-element list `[light, mid, dark]` (see `ramp`) shades the
//! shape with the light from the top-left; `-1` erases. Coordinates are pixels from the
//! top-left, `x` to the right and `y` down. Sprites are shared handles: a helper function that
//! draws on the sprite it receives changes the caller's sprite (use `.copy()` for a clone).

use std::cell::RefCell;
use std::rc::Rc;

use rhai::{Array, Dynamic, Engine, EvalAltResult, INT};

use geomeshy_sprite::{self as spr, palette, Anim, Canvas, Paint, SpriteItem, INK};

use crate::api::num;

type Res<T> = Result<T, Box<EvalAltResult>>;

fn err<T>(msg: impl Into<String>) -> Res<T> {
    Err(msg.into().into())
}

/// A pixel canvas shared by reference.
#[derive(Clone)]
pub struct Sprite(pub Rc<RefCell<Canvas>>);

impl Sprite {
    pub fn new(c: Canvas) -> Sprite {
        Sprite(Rc::new(RefCell::new(c)))
    }
}

/// `0xRRGGBB`, `-1` (erase) or a ramp `[light, mid, dark]`.
fn paint(d: &Dynamic) -> Res<Paint> {
    if let Ok(i) = d.as_int() {
        return Ok(if i < 0 {
            Paint::Erase
        } else {
            Paint::Flat(i as u32 & 0xff_ffff)
        });
    }
    if let Some(a) = d.read_lock::<Array>() {
        let v: Vec<INT> = a.iter().filter_map(|x| x.as_int().ok()).collect();
        if v.len() == a.len() {
            let c = |i: INT| i as u32 & 0xff_ffff;
            match v.len() {
                1 => return Ok(Paint::Flat(c(v[0]))),
                3 => return Ok(Paint::Ramp([c(v[0]), c(v[1]), c(v[2])])),
                _ => {}
            }
        }
    }
    err(format!(
        "expected a color: 0xRRGGBB, a ramp [light, mid, dark] (see ramp()) or -1 to erase; got {}",
        d.type_name()
    ))
}

fn color(d: &Dynamic) -> Res<u32> {
    match d.as_int() {
        Ok(i) if i >= 0 => Ok(i as u32 & 0xff_ffff),
        _ => err(format!("expected a color 0xRRGGBB, got {}", d.type_name())),
    }
}

fn int(d: &Dynamic) -> Res<i64> {
    Ok(num(d)?.round() as i64)
}

fn size(d: &Dynamic, what: &str) -> Res<usize> {
    let n = int(d)?;
    if !(1..=4096).contains(&n) {
        return err(format!("{what} must be between 1 and 4096"));
    }
    Ok(n as usize)
}

fn ramp_dyn(r: [u32; 3]) -> Dynamic {
    Dynamic::from_array(r.iter().map(|c| Dynamic::from_int(*c as INT)).collect())
}

fn sprite_of(d: &Dynamic) -> Res<Sprite> {
    d.clone()
        .try_cast::<Sprite>()
        .ok_or_else(|| format!("expected a sprite, got {}", d.type_name()).into())
}

/// An animated sheet: a sprite plus how it splits into frames (`anim(...)` in scripts).
#[derive(Clone)]
pub struct AnimSprite {
    pub canvas: Canvas,
    pub anim: Anim,
}

fn item_of(name: String, d: &Dynamic) -> Result<SpriteItem, String> {
    if let Some(a) = d.clone().try_cast::<AnimSprite>() {
        return Ok(SpriteItem { name, canvas: a.canvas, anim: Some(a.anim) });
    }
    let s = sprite_of(d).map_err(|_| format!("expected a sprite or anim(...), got {}", d.type_name()))?;
    let c = s.0.borrow().clone();
    Ok(SpriteItem { name, canvas: c, anim: None })
}

fn is_sprite_like(d: &Dynamic) -> bool {
    d.is::<Sprite>() || d.is::<AnimSprite>()
}

/// Every sprite in `d`: one sprite or animation, a list, or a map of name -> sprite.
pub fn collect(d: Dynamic) -> Result<Vec<SpriteItem>, String> {
    if is_sprite_like(&d) {
        return Ok(vec![item_of(String::new(), &d)?]);
    }
    if let Some(a) = d.read_lock::<Array>() {
        return a.iter().enumerate().map(|(i, x)| item_of(format!("{i:02}"), x)).collect();
    }
    if let Some(m) = d.read_lock::<rhai::Map>() {
        return m.iter().map(|(k, v)| item_of(k.to_string(), v)).collect();
    }
    Err("build() must return a sprite, a list of sprites or a map name -> sprite".into())
}

fn anim_from(frames: Array, m: rhai::Map) -> Res<AnimSprite> {
    let take = |l: &Array| -> Res<Vec<Canvas>> {
        l.iter().map(|x| sprite_of(x).map(|s| s.0.borrow().clone())).collect()
    };
    let mut rows: Vec<Vec<Canvas>> = vec![];
    if frames.first().is_some_and(|f| f.is_array()) {
        for r in frames.iter() {
            let l = r.read_lock::<Array>().ok_or("anim: every row must be a list of sprites")?;
            rows.push(take(&l)?);
        }
    } else {
        rows.push(take(&frames)?);
    }
    if rows.iter().all(|r| r.is_empty()) {
        return err("anim: no frames");
    }
    let refs: Vec<Vec<&Canvas>> = rows.iter().map(|r| r.iter().collect()).collect();
    let c = Canvas::sheet(&refs);
    let fw = rows.iter().flatten().map(|c| c.w).max().unwrap_or(1);
    let fh = rows.iter().flatten().map(|c| c.h).max().unwrap_or(1);
    let a = anim_opts(&m, [fw, fh])?;
    a.check(&c)?;
    Ok(AnimSprite { canvas: c, anim: a })
}

/// Options of `anim(...)`: fps, repeat, rows (names), frame ([w, h] or n).
fn anim_opts(m: &rhai::Map, guess: [usize; 2]) -> Res<Anim> {
    let mut a = Anim { frame: guess, fps: 8.0, looped: true, rows: vec![] };
    for (k, v) in m {
        match k.as_str() {
            "fps" => a.fps = num(v)?,
            "repeat" => a.looped = v.as_bool().map_err(|_| "anim: repeat is true or false")?,
            "rows" => {
                let l = v.read_lock::<Array>().ok_or("anim: rows is a list of names")?;
                a.rows = l.iter().map(|x| x.to_string()).collect();
            }
            "frame" => {
                a.frame = if let Some(l) = v.read_lock::<Array>() {
                    if l.len() != 2 {
                        return err("anim: frame is [w, h] or n");
                    }
                    [size(&l[0], "frame width")?, size(&l[1], "frame height")?]
                } else {
                    let n = size(v, "frame")?;
                    [n, n]
                }
            }
            other => return err(format!("anim: unknown option `{other}`. Options: fps, repeat, rows, frame")),
        }
    }
    Ok(a)
}

fn palette_list(d: &Dynamic) -> Res<Vec<u32>> {
    if let Ok(name) = d.clone().into_string() {
        return palette::named(&name)
            .map(|p| p.to_vec())
            .ok_or_else(|| format!("unknown palette `{name}`; known: pico8, sweetie16").into());
    }
    let a = d.read_lock::<Array>().ok_or("expected a palette: a list of 0xRRGGBB or a name")?;
    a.iter().map(color).collect()
}

pub fn register(e: &mut Engine) {
    e.register_type_with_name::<Sprite>("Sprite")
        .register_get("w", |s: &mut Sprite| s.0.borrow().w as INT)
        .register_get("h", |s: &mut Sprite| s.0.borrow().h as INT)
        .register_fn("to_string", |s: &mut Sprite| {
            let c = s.0.borrow();
            format!("Sprite({}x{}, {} colors)", c.w, c.h, c.colors().len())
        })
        .register_fn("to_debug", |s: &mut Sprite| {
            let c = s.0.borrow();
            format!("Sprite({}x{}, {} colors)", c.w, c.h, c.colors().len())
        })
        .register_fn("copy", |s: &mut Sprite| Sprite::new(s.0.borrow().clone()))
        // --- drawing (in place) ---
        .register_fn("px", |s: &mut Sprite, x: Dynamic, y: Dynamic, c: Dynamic| -> Res<()> {
            let p = paint(&c)?;
            s.0.borrow_mut().set(int(&x)?, int(&y)?, p);
            Ok(())
        })
        .register_fn(
            "rect",
            |s: &mut Sprite, x: Dynamic, y: Dynamic, w: Dynamic, h: Dynamic, c: Dynamic| -> Res<()> {
                let p = paint(&c)?;
                s.0.borrow_mut().rect(int(&x)?, int(&y)?, int(&w)?, int(&h)?, p);
                Ok(())
            },
        )
        .register_fn(
            "hline",
            |s: &mut Sprite, x: Dynamic, y: Dynamic, len: Dynamic, c: Dynamic| -> Res<()> {
                let p = paint(&c)?;
                s.0.borrow_mut().rect(int(&x)?, int(&y)?, int(&len)?, 1, p);
                Ok(())
            },
        )
        .register_fn(
            "vline",
            |s: &mut Sprite, x: Dynamic, y: Dynamic, len: Dynamic, c: Dynamic| -> Res<()> {
                let p = paint(&c)?;
                s.0.borrow_mut().rect(int(&x)?, int(&y)?, 1, int(&len)?, p);
                Ok(())
            },
        )
        .register_fn(
            "line",
            |s: &mut Sprite, x0: Dynamic, y0: Dynamic, x1: Dynamic, y1: Dynamic, c: Dynamic| -> Res<()> {
                let p = paint(&c)?;
                s.0.borrow_mut().line(int(&x0)?, int(&y0)?, int(&x1)?, int(&y1)?, p);
                Ok(())
            },
        )
        .register_fn(
            "ellipse",
            |s: &mut Sprite, cx: Dynamic, cy: Dynamic, rx: Dynamic, ry: Dynamic, c: Dynamic| -> Res<()> {
                let p = paint(&c)?;
                s.0.borrow_mut().ellipse(num(&cx)?, num(&cy)?, num(&rx)?, num(&ry)?, p);
                Ok(())
            },
        )
        .register_fn(
            "ball",
            |s: &mut Sprite, cx: Dynamic, cy: Dynamic, rx: Dynamic, ry: Dynamic, c: Dynamic| -> Res<()> {
                let p = paint(&c)?;
                s.0.borrow_mut().ball(num(&cx)?, num(&cy)?, num(&rx)?, num(&ry)?, p);
                Ok(())
            },
        )
        .register_fn(
            "limb",
            |s: &mut Sprite,
             x0: Dynamic,
             y0: Dynamic,
             x1: Dynamic,
             y1: Dynamic,
             r0: Dynamic,
             r1: Dynamic,
             c: Dynamic|
             -> Res<()> {
                let p = paint(&c)?;
                s.0.borrow_mut().limb(num(&x0)?, num(&y0)?, num(&x1)?, num(&y1)?, num(&r0)?, num(&r1)?, p);
                Ok(())
            },
        )
        .register_fn("poly", |s: &mut Sprite, pts: Dynamic, c: Dynamic| -> Res<()> {
            let p = paint(&c)?;
            let a = pts
                .read_lock::<Array>()
                .ok_or("poly: expected a list of [x, y] points")?;
            let pts = a
                .iter()
                .map(|q| {
                    let q = q.read_lock::<Array>().ok_or("poly: expected [x, y]")?;
                    if q.len() != 2 {
                        return err("poly: expected [x, y]");
                    }
                    Ok((num(&q[0])?, num(&q[1])?))
                })
                .collect::<Res<Vec<_>>>()?;
            s.0.borrow_mut().poly(&pts, p);
            Ok(())
        })
        .register_fn("outline", |s: &mut Sprite, c: Dynamic| -> Res<()> {
            let c = color(&c)?;
            s.0.borrow_mut().outline(c);
            Ok(())
        })
        .register_fn("outline_sel", |s: &mut Sprite, amount: Dynamic| -> Res<()> {
            let a = num(&amount)?;
            s.0.borrow_mut().outline_sel(INK, a);
            Ok(())
        })
        .register_fn("outline_sel", |s: &mut Sprite, ink: Dynamic, amount: Dynamic| -> Res<()> {
            let (c, a) = (color(&ink)?, num(&amount)?);
            s.0.borrow_mut().outline_sel(c, a);
            Ok(())
        })
        .register_fn("paste", |s: &mut Sprite, src: Sprite, x: Dynamic, y: Dynamic| -> Res<()> {
            let (x, y) = (int(&x)?, int(&y)?);
            let src = src.0.borrow().clone();
            s.0.borrow_mut().paste(&src, x, y);
            Ok(())
        })
        .register_fn("recolor", |s: &mut Sprite, from: Dynamic, to: Dynamic| -> Res<()> {
            let (f, t) = (color(&from)?, color(&to)?);
            s.0.borrow_mut().recolor(f, t);
            Ok(())
        })
        .register_fn("clear", |s: &mut Sprite| {
            let mut c = s.0.borrow_mut();
            let (w, h) = (c.w, c.h);
            *c = Canvas::new(w, h);
        })
        // --- reading ---
        .register_fn("get", |s: &mut Sprite, x: Dynamic, y: Dynamic| -> Res<INT> {
            let (x, y) = (int(&x)?, int(&y)?);
            Ok(match s.0.borrow().get(x, y) {
                Some(p) if p[3] > 0 => spr::pack([p[0], p[1], p[2]]) as INT,
                _ => -1,
            })
        })
        .register_fn("swap", |s: &mut Sprite, from: Dynamic, to: Dynamic| -> Res<()> {
            let (f, t) = (palette_list(&from)?, palette_list(&to)?);
            if f.len() != t.len() {
                return err(format!("swap: {} colors to replace but {} new colors", f.len(), t.len()));
            }
            s.0.borrow_mut().swap(&f, &t);
            Ok(())
        })
        .register_fn("quantize", |s: &mut Sprite, pal: Dynamic| -> Res<()> {
            let p = palette_list(&pal)?;
            s.0.borrow_mut().quantize(&p);
            Ok(())
        })
        .register_fn("anim", |s: &mut Sprite, m: rhai::Map| -> Res<AnimSprite> {
            let c = s.0.borrow().clone();
            let rows = m.get("rows").and_then(|r| r.read_lock::<Array>().map(|a| a.len())).unwrap_or(1).max(1);
            let side = c.h / rows;
            let a = anim_opts(&m, [side.max(1), side.max(1)])?;
            a.check(&c)?;
            Ok(AnimSprite { canvas: c, anim: a })
        })
        .register_fn("colors", |s: &mut Sprite| -> Array {
            s.0.borrow()
                .colors()
                .into_iter()
                .map(|c| Dynamic::from_int(c as INT))
                .collect()
        })
        // --- new sprites ---
        .register_fn("mirror_x", |s: &mut Sprite| Sprite::new(s.0.borrow().mirror_x()))
        .register_fn("shift", |s: &mut Sprite, dx: Dynamic, dy: Dynamic| -> Res<Sprite> {
            Ok(Sprite::new(s.0.borrow().shift(int(&dx)?, int(&dy)?)))
        })
        .register_fn(
            "crop",
            |s: &mut Sprite, x: Dynamic, y: Dynamic, w: Dynamic, h: Dynamic| -> Res<Sprite> {
                Ok(Sprite::new(s.0.borrow().crop(int(&x)?, int(&y)?, size(&w, "width")?, size(&h, "height")?)))
            },
        )
        .register_fn("zoom", |s: &mut Sprite, n: Dynamic| -> Res<Sprite> {
            Ok(Sprite::new(s.0.borrow().zoom(size(&n, "zoom")?)))
        });

    e.register_type_with_name::<AnimSprite>("Anim")
        .register_get("frames", |a: &mut AnimSprite| a.anim.columns(&a.canvas) as INT)
        .register_get("rows", |a: &mut AnimSprite| a.anim.row_count(&a.canvas) as INT)
        .register_fn("to_string", |a: &mut AnimSprite| {
            format!("Anim({}x{} frames of {}x{}, {} fps)", a.anim.columns(&a.canvas), a.anim.row_count(&a.canvas), a.anim.frame[0], a.anim.frame[1], a.anim.fps)
        });
    // `anim(frames, opts)`: a list of frames (one row) or of rows (lists of frames).
    e.register_fn("anim", anim_from);
    e.register_fn("anim", |frames: Array| anim_from(frames, rhai::Map::new()));
    e.register_fn("palette", |name: &str| -> Res<Array> {
        palette::named(name)
            .map(|p| p.iter().map(|c| Dynamic::from_int(*c as INT)).collect())
            .ok_or_else(|| format!("unknown palette `{name}`; known: pico8, sweetie16").into())
    });
    e.register_fn("sprite", |w: Dynamic, h: Dynamic| -> Res<Sprite> {
        Ok(Sprite::new(Canvas::new(size(&w, "width")?, size(&h, "height")?)))
    });
    // A grid of sprites: `sheet([[a, b, c], [d, e, f]])`; each cell is as large as the largest.
    e.register_fn("sheet", |rows: Dynamic| -> Res<Sprite> {
        let a = rows
            .read_lock::<Array>()
            .ok_or("sheet: expected a list of rows, each a list of sprites")?;
        let mut owned: Vec<Vec<Canvas>> = Vec::new();
        for r in a.iter() {
            let r = r
                .read_lock::<Array>()
                .ok_or("sheet: expected a list of rows, each a list of sprites")?;
            owned.push(
                r.iter()
                    .map(|c| sprite_of(c).map(|s| s.0.borrow().clone()))
                    .collect::<Res<_>>()?,
            );
        }
        let refs: Vec<Vec<&Canvas>> = owned.iter().map(|r| r.iter().collect()).collect();
        Ok(Sprite::new(Canvas::sheet(&refs)))
    });
    // --- colors: all `0xRRGGBB` ints ---
    e.register_fn("ramp", |c: Dynamic| -> Res<Dynamic> { Ok(ramp_dyn(spr::ramp(color(&c)?))) });
    e.register_fn("lighten", |c: Dynamic, t: Dynamic| -> Res<INT> {
        Ok(spr::lighten(color(&c)?, num(&t)?) as INT)
    });
    e.register_fn("darken", |c: Dynamic, t: Dynamic| -> Res<INT> {
        Ok(spr::darken(color(&c)?, num(&t)?) as INT)
    });
    e.register_fn("mixc", |a: Dynamic, b: Dynamic, t: Dynamic| -> Res<INT> {
        Ok(spr::mix(color(&a)?, color(&b)?, num(&t)?) as INT)
    });
}
