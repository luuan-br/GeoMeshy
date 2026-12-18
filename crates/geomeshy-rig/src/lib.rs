//! Skeletal animation for GeoMeshy meshes.
//!
//! A [`Skeleton`] is a tree of bones placed in the model's rest pose (no rest rotation: a
//! bone is its head position, a tail that gives its direction, and a parent). A [`Clip`]
//! animates bones with rotation keys (degrees about X, then Y, then Z, relative to the rest
//! pose) and position keys (an offset from the rest position, usually on the root). A [`Rig`]
//! binds a mesh to the skeleton: each vertex gets up to four bone weights, from its distance to
//! the bones, or all on one bone for parts listed in `bind` (a sword in a hand).
//!
//! [`Rig::pose`] deforms a mesh on the CPU (linear blend skinning), so frames of an animation
//! can be rendered; `geomeshy-export` writes the same data as a skinned, animated glTF.

use geomeshy_core::Vec3;
use geomeshy_mesh::Mesh;

/// Rotation as a unit quaternion `[x, y, z, w]`.
pub type Quat = [f64; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub head: Vec3,
    pub tail: Vec3,
}

/// Bones in creation order; a parent always comes before its children.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skeleton {
    pub bones: Vec<Bone>,
}

impl Skeleton {
    pub fn find(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == name)
    }

    /// Add a bone. `parent` is empty for a root. Without `tail`, the bone points from its
    /// parent's head through its own head (or up, for a root), a fifth of a meter long;
    /// [`Skeleton::finish`] later points it at its children.
    pub fn add(&mut self, name: &str, parent: &str, head: Vec3, tail: Option<Vec3>) -> Result<usize, String> {
        if name.is_empty() {
            return Err("bone: give a name".into());
        }
        if self.find(name).is_some() {
            return Err(format!("bone `{name}` already exists"));
        }
        let parent = if parent.is_empty() {
            None
        } else {
            Some(self.find(parent).ok_or_else(|| format!("bone `{name}`: no parent named `{parent}` (add parents first)"))?)
        };
        let tail = tail.unwrap_or_else(|| {
            let dir = parent
                .map(|p| head - self.bones[p].head)
                .filter(|d| d.length() > 1e-6)
                .unwrap_or(Vec3::Y);
            head + dir.normalize() * 0.2
        });
        self.bones.push(Bone { name: name.into(), parent, head, tail });
        Ok(self.bones.len() - 1)
    }

    /// Point every bone without an explicit tail at the average head of its children.
    pub fn finish(&mut self, explicit: &[bool]) {
        for i in 0..self.bones.len() {
            if explicit.get(i).copied().unwrap_or(false) {
                continue;
            }
            let kids: Vec<Vec3> = self.bones.iter().filter(|b| b.parent == Some(i)).map(|b| b.head).collect();
            if !kids.is_empty() {
                let avg = kids.iter().fold(Vec3::ZERO, |a, k| a + *k) / kids.len() as f64;
                if (avg - self.bones[i].head).length() > 1e-6 {
                    self.bones[i].tail = avg;
                }
            }
        }
    }

    /// Head relative to the parent's head (the joint's rest translation).
    pub fn local(&self, i: usize) -> Vec3 {
        let b = &self.bones[i];
        b.head - b.parent.map_or(Vec3::ZERO, |p| self.bones[p].head)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// Degrees about X, then Y, then Z.
    Rotation,
    /// Offset from the rest position, meters.
    Position,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub bone: usize,
    pub channel: Channel,
    /// `(time, value)`, sorted by time.
    pub keys: Vec<(f64, Vec3)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub name: String,
    pub length: f64,
    pub looped: bool,
    pub tracks: Vec<Track>,
}

impl Clip {
    /// Keys as exported: a looping clip gets its first key repeated at `length` when its last
    /// key is earlier, so it wraps without a jump.
    pub fn keys(&self, t: &Track) -> Vec<(f64, Vec3)> {
        let mut k = t.keys.clone();
        if self.looped {
            if let (Some(first), Some(last)) = (k.first().copied(), k.last().copied()) {
                if last.0 < self.length - 1e-9 && first.0 <= 1e-9 {
                    k.push((self.length, first.1));
                }
            }
        }
        k
    }
}

/// Quaternion for rotations about X, then Y, then Z (degrees).
pub fn euler(deg: Vec3) -> Quat {
    let axis = |i: usize, a: f64| {
        let (s, c) = (a.to_radians() / 2.0).sin_cos();
        let mut q = [0.0, 0.0, 0.0, c];
        q[i] = s;
        q
    };
    qmul(axis(2, deg.z), qmul(axis(1, deg.y), axis(0, deg.x)))
}

pub fn qmul(a: Quat, b: Quat) -> Quat {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn slerp(a: Quat, mut b: Quat, t: f64) -> Quat {
    let mut d: f64 = (0..4).map(|i| a[i] * b[i]).sum();
    if d < 0.0 {
        b = b.map(|x| -x);
        d = -d;
    }
    let (wa, wb) = if d > 0.9995 {
        (1.0 - t, t)
    } else {
        let th = d.clamp(-1.0, 1.0).acos();
        let s = th.sin();
        (((1.0 - t) * th).sin() / s, (t * th).sin() / s)
    };
    let q = [0, 1, 2, 3].map(|i| a[i] * wa + b[i] * wb);
    let n = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    q.map(|x| x / n)
}

/// Rotate `v` by the unit quaternion `q`.
pub fn rotate(q: Quat, v: Vec3) -> Vec3 {
    let u = Vec3::new(q[0], q[1], q[2]);
    let t = u.cross(v) * 2.0;
    v + t * q[3] + u.cross(t)
}

/// A mesh bound to a skeleton, with its animations.
#[derive(Clone, Debug, PartialEq)]
pub struct Rig {
    pub skeleton: Skeleton,
    pub clips: Vec<Clip>,
    /// Parts (mesh layers) that follow one bone rigidly.
    pub bind: Vec<(String, usize)>,
    /// Falloff of automatic weights with distance (higher = sharper joints).
    pub power: f64,
}

fn segment_distance(p: Vec3, a: Vec3, b: Vec3) -> f64 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.dot(ab).max(1e-12)).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

impl Rig {
    pub fn check(&self) -> Result<(), String> {
        if self.skeleton.bones.is_empty() {
            return Err("rig: the skeleton has no bones".into());
        }
        if self.skeleton.bones.len() > 255 {
            return Err("rig: at most 255 bones".into());
        }
        for c in &self.clips {
            if !(c.length > 0.0) {
                return Err(format!("clip `{}`: length must be positive", c.name));
            }
            for t in &c.tracks {
                if t.keys.is_empty() {
                    return Err(format!("clip `{}`: a track has no keys", c.name));
                }
                if t.keys.windows(2).any(|w| w[1].0 <= w[0].0) {
                    return Err(format!("clip `{}`: key times must increase", c.name));
                }
                if t.keys.iter().any(|k| k.0 < 0.0 || k.0 > c.length + 1e-9) {
                    return Err(format!("clip `{}`: key times must be within 0..{}", c.name, c.length));
                }
            }
        }
        Ok(())
    }

    /// Up to four `(bone, weight)` pairs for a vertex at `p` in part `layer`, summing to 1.
    pub fn weights(&self, p: Vec3, layer: &str) -> [(usize, f64); 4] {
        if let Some((_, b)) = self.bind.iter().find(|(n, _)| n == layer) {
            return [(*b, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)];
        }
        let mut w: Vec<(usize, f64)> = self
            .skeleton
            .bones
            .iter()
            .enumerate()
            .map(|(i, b)| (i, 1.0 / (segment_distance(p, b.head, b.tail) + 0.01).powf(self.power)))
            .collect();
        w.sort_by(|a, b| b.1.total_cmp(&a.1));
        w.truncate(4);
        let s: f64 = w.iter().map(|x| x.1).sum();
        let mut out = [(0, 0.0); 4];
        for (i, (b, x)) in w.into_iter().enumerate() {
            let x = x / s;
            out[i] = (b, if x < 0.01 { 0.0 } else { x });
        }
        let s: f64 = out.iter().map(|x| x.1).sum();
        out.map(|(b, x)| (b, x / s))
    }

    /// Local `(rotation, position offset)` of every bone at time `t` of clip `c`.
    pub fn sample(&self, c: &Clip, t: f64) -> Vec<(Quat, Vec3)> {
        let t = if c.looped { t.rem_euclid(c.length) } else { t.clamp(0.0, c.length) };
        let mut out = vec![([0.0, 0.0, 0.0, 1.0], Vec3::ZERO); self.skeleton.bones.len()];
        for tr in &c.tracks {
            let keys = c.keys(tr);
            let i = keys.partition_point(|k| k.0 <= t);
            let (a, b, k) = if i == 0 {
                (keys[0], keys[0], 0.0)
            } else if i >= keys.len() {
                (keys[keys.len() - 1], keys[keys.len() - 1], 0.0)
            } else {
                let (a, b) = (keys[i - 1], keys[i]);
                (a, b, (t - a.0) / (b.0 - a.0))
            };
            match tr.channel {
                Channel::Rotation => out[tr.bone].0 = slerp(euler(a.1), euler(b.1), k),
                Channel::Position => out[tr.bone].1 = a.1 + (b.1 - a.1) * k,
            }
        }
        out
    }

    /// World `(rotation, translation)` of every joint for local poses `local`.
    pub fn world(&self, local: &[(Quat, Vec3)]) -> Vec<(Quat, Vec3)> {
        let mut g: Vec<(Quat, Vec3)> = Vec::with_capacity(local.len());
        for (i, b) in self.skeleton.bones.iter().enumerate() {
            let l = self.skeleton.local(i) + local[i].1;
            let (q, t) = match b.parent {
                None => (local[i].0, l),
                Some(p) => {
                    let (pq, pt) = g[p];
                    (qmul(pq, local[i].0), pt + rotate(pq, l))
                }
            };
            g.push((q, t));
        }
        g
    }

    /// The mesh deformed to time `t` of clip `clip` (linear blend skinning).
    pub fn pose(&self, m: &Mesh, clip: usize, t: f64) -> Mesh {
        let Some(c) = self.clips.get(clip) else { return m.clone() };
        let g = self.world(&self.sample(c, t));
        let mut layer = vec![String::new(); m.v.len()];
        for (name, faces) in m.layers() {
            for f in faces {
                for &vi in &m.f[f] {
                    layer[vi as usize] = name.clone();
                }
            }
        }
        let mut out = m.clone();
        for (i, v) in m.v.iter().enumerate() {
            let mut p = Vec3::ZERO;
            for (b, w) in self.weights(*v, &layer[i]) {
                if w == 0.0 {
                    continue;
                }
                let (q, tr) = g[b];
                p += (rotate(q, *v - self.skeleton.bones[b].head) + tr) * w;
            }
            out.v[i] = p;
        }
        out
    }
}

#[cfg(test)]
mod tests;
