//! Skeletal animation in scripts.
//!
//! ```rhai
//! fn build() {
//!     let corpo = join([ ... ]);
//!     let sk = skeleton();
//!     sk.bone("quadril", "", [0, 0.9, 0]);
//!     sk.bone("coxa_e", "quadril", [0.12, 0.85, 0]);
//!     sk.bone("canela_e", "coxa_e", [0.12, 0.45, 0]);
//!     sk.mirror_x("_e", "_d");                  // copies *_e bones to *_d at -x
//!     let andar = clip("andar", 1.0);           // loops; clip(name, length, false) plays once
//!     andar.rot("coxa_e", [[0, 25, 0, 0], [0.5, -25, 0, 0]]);   // [t, x°, y°, z°]
//!     andar.pos("quadril", [[0, 0, 0, 0], [0.25, 0, 0.03, 0], [0.5, 0, 0, 0]]);  // [t, dx, dy, dz]
//!     rig(corpo, sk, [andar], #{ bind: #{ espada: "mao_d" } })
//! }
//! ```

use std::cell::RefCell;
use std::rc::Rc;

use geomeshy_core::Vec3;
use geomeshy_mesh::Mesh;
use geomeshy_rig::{Channel, Clip, Rig, Skeleton, Track};
use rhai::{Array, Dynamic, Engine, EvalAltResult, Map, INT};

use crate::api::{num, pt};

type Res<T> = Result<T, Box<EvalAltResult>>;

fn err<T>(msg: impl Into<String>) -> Res<T> {
    Err(msg.into().into())
}

/// Skeleton under construction (shared handle), with which bones got an explicit tail.
#[derive(Clone)]
pub struct SkeletonH(Rc<RefCell<(Skeleton, Vec<bool>)>>);

#[derive(Clone, Default)]
struct ClipDraft {
    name: String,
    length: f64,
    looped: bool,
    tracks: Vec<(String, Channel, Vec<(f64, Vec3)>)>,
}

#[derive(Clone)]
pub struct ClipH(Rc<RefCell<ClipDraft>>);

/// What `rig(...)` returns: a mesh with its skeleton and animations.
#[derive(Clone)]
pub struct Rigged {
    pub mesh: Mesh,
    pub rig: Rig,
}

fn keys(d: &Array, what: &str) -> Res<Vec<(f64, Vec3)>> {
    let bad = || format!("{what}: give keys [[t, x, y, z], ...]");
    let mut out = vec![];
    for k in d {
        let k = k.read_lock::<Array>().ok_or_else(bad)?;
        if k.len() != 4 {
            return err(bad());
        }
        out.push((num(&k[0])?, Vec3::new(num(&k[1])?, num(&k[2])?, num(&k[3])?)));
    }
    if out.is_empty() {
        return err(bad());
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(out)
}

fn add_bone(s: &mut SkeletonH, name: &str, parent: &str, head: Dynamic, tail: Option<Dynamic>) -> Res<()> {
    let head = pt(&head)?;
    let tail = match tail {
        Some(t) => Some(pt(&t)?),
        None => None,
    };
    let mut b = s.0.borrow_mut();
    b.0.add(name, parent, head, tail)?;
    b.1.push(tail.is_some());
    Ok(())
}

fn rig(mesh: Mesh, sk: SkeletonH, clips: Array, opts: Map) -> Res<Rigged> {
    let (mut skeleton, explicit) = sk.0.borrow().clone();
    skeleton.finish(&explicit);
    let bone = |n: &str, what: &str| -> Res<usize> {
        skeleton.find(n).ok_or_else(|| format!("{what}: no bone named `{n}`").into())
    };
    let mut out = vec![];
    for c in clips {
        let c = c.try_cast::<ClipH>().ok_or("rig: the third argument is a list of clip(...)")?;
        let d = c.0.borrow();
        let mut tracks = vec![];
        for (b, ch, k) in &d.tracks {
            tracks.push(Track { bone: bone(b, &format!("clip `{}`", d.name))?, channel: *ch, keys: k.clone() });
        }
        out.push(Clip { name: d.name.clone(), length: d.length, looped: d.looped, tracks });
    }
    let mut bind = vec![];
    let mut power = 4.0;
    for (k, v) in opts {
        match k.as_str() {
            "bind" => {
                let m = v.read_lock::<Map>().ok_or("rig: bind is a map part -> bone")?;
                for (part, b) in m.iter() {
                    let b = b.clone().into_string().map_err(|_| "rig: bind values are bone names")?;
                    bind.push((part.to_string(), bone(&b, "rig bind")?));
                }
            }
            "power" => power = num(&v)?,
            other => return err(format!("rig: unknown option `{other}`. Options: bind, power")),
        }
    }
    let r = Rig { skeleton, clips: out, bind, power };
    r.check()?;
    let names: Vec<String> = mesh.layers().into_iter().map(|(n, _)| n).collect();
    if let Some((p, _)) = r.bind.iter().find(|(p, _)| !names.contains(p)) {
        return err(format!("rig bind: the mesh has no part named `{p}` (parts: {})", names.join(", ")));
    }
    Ok(Rigged { mesh, rig: r })
}

pub fn register(e: &mut Engine) {
    e.register_type_with_name::<SkeletonH>("Skeleton")
        .register_type_with_name::<ClipH>("Clip")
        .register_type_with_name::<Rigged>("Rigged")
        .register_fn("skeleton", || SkeletonH(Rc::new(RefCell::new((Skeleton::default(), vec![])))))
        .register_fn("bone", |s: &mut SkeletonH, name: &str, parent: &str, head: Dynamic| add_bone(s, name, parent, head, None))
        .register_fn("bone", |s: &mut SkeletonH, name: &str, parent: &str, head: Dynamic, tail: Dynamic| {
            add_bone(s, name, parent, head, Some(tail))
        })
        // copies every bone whose name ends with `from` to the same name ending with `to`, at -x
        .register_fn("mirror_x", |s: &mut SkeletonH, from: &str, to: &str| -> Res<()> {
            let (sk, explicit) = s.0.borrow().clone();
            let flip = |v: Vec3| Vec3::new(-v.x, v.y, v.z);
            let rename = |n: &str| n.strip_suffix(from).map(|b| format!("{b}{to}"));
            for (i, b) in sk.bones.iter().enumerate() {
                let Some(new) = rename(&b.name) else { continue };
                let parent = b.parent.map(|p| sk.bones[p].name.clone()).unwrap_or_default();
                let parent = rename(&parent).filter(|_| !parent.is_empty()).unwrap_or(parent);
                let tail = explicit.get(i).copied().unwrap_or(false).then(|| Dynamic::from(flip(b.tail)));
                add_bone(s, &new, &parent, Dynamic::from(flip(b.head)), tail)?;
            }
            Ok(())
        })
        .register_get("bones", |s: &mut SkeletonH| s.0.borrow().0.bones.len() as INT)
        .register_fn("clip", |name: &str, length: Dynamic| -> Res<ClipH> {
            Ok(ClipH(Rc::new(RefCell::new(ClipDraft { name: name.into(), length: num(&length)?, looped: true, tracks: vec![] }))))
        })
        .register_fn("clip", |name: &str, length: Dynamic, looped: bool| -> Res<ClipH> {
            Ok(ClipH(Rc::new(RefCell::new(ClipDraft { name: name.into(), length: num(&length)?, looped, tracks: vec![] }))))
        })
        .register_fn("rot", |c: &mut ClipH, bone: &str, k: Array| -> Res<()> {
            let k = keys(&k, "rot")?;
            c.0.borrow_mut().tracks.push((bone.into(), Channel::Rotation, k));
            Ok(())
        })
        .register_fn("pos", |c: &mut ClipH, bone: &str, k: Array| -> Res<()> {
            let k = keys(&k, "pos")?;
            c.0.borrow_mut().tracks.push((bone.into(), Channel::Position, k));
            Ok(())
        })
        .register_get("length", |c: &mut ClipH| c.0.borrow().length)
        .register_fn("rig", |m: Mesh, s: SkeletonH, clips: Array| rig(m, s, clips, Map::new()))
        .register_fn("rig", rig)
        .register_fn("to_string", |r: &mut Rigged| {
            format!("Rigged({} bones, {} clips)", r.rig.skeleton.bones.len(), r.rig.clips.len())
        });
}
