//! Skinned, animated glTF: the mesh layers share one skin bound to the rig's joints, and each
//! clip becomes a glTF animation (rotation and translation channels, linear interpolation).
//! Godot imports it as a `Skeleton3D` with an `AnimationPlayer`; three.js plays it with an
//! `AnimationMixer`.

use geomeshy_core::Vec3;
use geomeshy_mesh::Mesh;
use geomeshy_rig::{euler, Channel, Rig};
use serde_json::{json, Value};

use crate::{linear, pack_glb, smooth_arrays};

struct Buf {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accs: Vec<Value>,
}

impl Buf {
    /// Add raw bytes as a buffer view and an accessor over it; returns the accessor index.
    fn add(&mut self, data: Vec<u8>, component: u32, kind: &str, count: usize, minmax: Option<(Vec<f64>, Vec<f64>)>) -> usize {
        let off = self.bytes.len();
        self.views.push(json!({"buffer": 0, "byteOffset": off, "byteLength": data.len()}));
        self.bytes.extend(data);
        while self.bytes.len() % 4 != 0 {
            self.bytes.push(0);
        }
        let mut a = json!({"bufferView": self.views.len() - 1, "componentType": component, "count": count, "type": kind});
        if let Some((lo, hi)) = minmax {
            a["min"] = json!(lo.iter().map(|x| *x as f32 as f64).collect::<Vec<_>>());
            a["max"] = json!(hi.iter().map(|x| *x as f32 as f64).collect::<Vec<_>>());
        }
        self.accs.push(a);
        self.accs.len() - 1
    }

    fn floats(&mut self, v: &[f64], kind: &str, count: usize, minmax: bool) -> usize {
        let mm = minmax.then(|| {
            let n = v.len() / count.max(1);
            let mut lo = vec![f64::MAX; n];
            let mut hi = vec![f64::MIN; n];
            for (i, x) in v.iter().enumerate() {
                let x = *x as f32 as f64;
                lo[i % n] = lo[i % n].min(x);
                hi[i % n] = hi[i % n].max(x);
            }
            (lo, hi)
        });
        let data = v.iter().flat_map(|x| (*x as f32).to_le_bytes()).collect();
        self.add(data, 5126, kind, count, mm)
    }
}

const MAX_COLORS: usize = 32;

fn key(c: [f64; 3]) -> u32 {
    let b = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
    (b(c[0]) << 16) | (b(c[1]) << 8) | b(c[2])
}

fn unkey(k: u32) -> [f64; 3] {
    [((k >> 16) & 255) as f64 / 255.0, ((k >> 8) & 255) as f64 / 255.0, (k & 255) as f64 / 255.0]
}

fn distinct_colors(m: &Mesh) -> Vec<u32> {
    let mut v: Vec<u32> = m.c.iter().map(|c| key(*c)).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Material for a color (linear RGB) or for vertex colors (`None`); `kind` 1 = metal, 2 = glow.
fn material(color: Option<[f64; 3]>, kind: u8) -> Value {
    let base = color.unwrap_or([1.0; 3]);
    let name = match color {
        Some(c) => format!("cor_{:06x}", key(c)),
        None => "cores_por_vertice".into(),
    };
    let (metal, rough) = if kind == 1 { (0.7, 0.35) } else { (0.0, 0.85) };
    let mut m = json!({"name": name, "pbrMetallicRoughness": {
        "baseColorFactor": [base[0], base[1], base[2], 1.0], "metallicFactor": metal, "roughnessFactor": rough}});
    if kind == 2 {
        m["emissiveFactor"] = json!(base);
    }
    m
}

fn flat3(v: &[Vec3]) -> Vec<f64> {
    v.iter().flat_map(|p| [p.x, p.y, p.z]).collect()
}

/// GLB of `m` skinned to `rig`, with one animation per clip.
pub fn to_glb_skinned(m: &Mesh, rig: &Rig) -> Vec<u8> {
    let normals = m.face_normals();
    let mut buf = Buf { bytes: vec![], views: vec![], accs: vec![] };
    let (mut meshes, mut nodes) = (vec![], vec![]);
    let layers = m.layers();
    let nb = rig.skeleton.bones.len();
    // Godot ignores vertex colors (COLOR_0) on import, so with few colors each one becomes a
    // material; past MAX_COLORS the mesh keeps vertex colors on one material.
    let colors = distinct_colors(m);
    let per_color = colors.len() <= MAX_COLORS;
    let mut materials: Vec<Value> = vec![];
    let mut mat_key: Vec<(u32, u8)> = vec![];
    let mut prims_by_layer: Vec<Vec<Value>> = vec![];
    for (g, idx) in &layers {
        let smooth = m.smooth.contains(g);
        let kind = if m.glow.contains(g) { 2 } else if m.metal.contains(g) { 1 } else { 0 };
        // faces of this layer grouped by color (or all together)
        let groups: Vec<(Option<u32>, Vec<usize>)> = if per_color {
            let mut gs: Vec<(Option<u32>, Vec<usize>)> = vec![];
            for &i in idx {
                let k = key(m.c[i]);
                match gs.iter_mut().find(|(c, _)| *c == Some(k)) {
                    Some((_, v)) => v.push(i),
                    None => gs.push((Some(k), vec![i])),
                }
            }
            gs
        } else {
            vec![(None, idx.clone())]
        };
        let mut prims = vec![];
        for (color, faces) in groups {
            let (pos, nrm, col): (Vec<Vec3>, Vec<Vec3>, Vec<[f64; 3]>) = if smooth {
                smooth_arrays(m, &faces)
            } else {
                let mut p = Vec::with_capacity(faces.len() * 3);
                let mut n = Vec::with_capacity(faces.len() * 3);
                let mut c = Vec::with_capacity(faces.len() * 3);
                for &i in &faces {
                    for v in m.tri(i) {
                        p.push(v);
                        n.push(normals[i]);
                        c.push(linear(m.c[i]));
                    }
                }
                (p, n, c)
            };
            let count = pos.len();
            if count == 0 {
                continue;
            }
            let mut joints: Vec<u8> = Vec::with_capacity(count * 8);
            let mut weights: Vec<f64> = Vec::with_capacity(count * 4);
            for p in &pos {
                for (b, w) in rig.weights(*p, g) {
                    joints.extend((b as u16).to_le_bytes());
                    weights.push(w);
                }
            }
            let a_pos = buf.floats(&flat3(&pos), "VEC3", count, true);
            let a_nrm = buf.floats(&flat3(&nrm), "VEC3", count, false);
            let a_j = buf.add(joints, 5123, "VEC4", count, None);
            let a_w = buf.floats(&weights, "VEC4", count, false);
            let mut attrs = json!({"POSITION": a_pos, "NORMAL": a_nrm, "JOINTS_0": a_j, "WEIGHTS_0": a_w});
            let mk = (color.unwrap_or(u32::MAX), kind);
            let mat = match mat_key.iter().position(|k| *k == mk) {
                Some(i) => i,
                None => {
                    materials.push(material(color.map(|c| linear(unkey(c))), kind));
                    mat_key.push(mk);
                    materials.len() - 1
                }
            };
            if color.is_none() {
                let cols: Vec<f64> = col.iter().flatten().copied().collect();
                attrs["COLOR_0"] = json!(buf.floats(&cols, "VEC3", count, false));
            }
            prims.push(json!({"attributes": attrs, "material": mat}));
        }
        prims_by_layer.push(prims);
    }
    for (gi, ((g, _), prims)) in layers.iter().zip(prims_by_layer).enumerate() {
        meshes.push(json!({"name": g, "extras": {"smooth": m.smooth.contains(g)}, "primitives": prims}));
        nodes.push(json!({"mesh": gi, "name": g, "skin": 0}));
    }
    let first_joint = nodes.len();
    // joints
    let sk = &rig.skeleton;
    for (i, b) in sk.bones.iter().enumerate() {
        let l = sk.local(i);
        let kids: Vec<usize> = (0..nb).filter(|&k| sk.bones[k].parent == Some(i)).map(|k| first_joint + k).collect();
        let mut n = json!({"name": b.name, "translation": [l.x, l.y, l.z]});
        if !kids.is_empty() {
            n["children"] = json!(kids);
        }
        nodes.push(n);
    }
    let ibm: Vec<f64> = sk
        .bones
        .iter()
        .flat_map(|b| [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -b.head.x, -b.head.y, -b.head.z, 1.0])
        .collect();
    let a_ibm = buf.floats(&ibm, "MAT4", nb, false);
    let roots: Vec<usize> = (0..nb).filter(|&i| sk.bones[i].parent.is_none()).map(|i| first_joint + i).collect();
    // animations
    let mut anims = vec![];
    for c in &rig.clips {
        let (mut samplers, mut channels) = (vec![], vec![]);
        for tr in &c.tracks {
            let keys = c.keys(tr);
            let times: Vec<f64> = keys.iter().map(|k| k.0).collect();
            let a_t = buf.floats(&times, "SCALAR", times.len(), true);
            let (out, kind, path) = match tr.channel {
                Channel::Rotation => (keys.iter().flat_map(|k| euler(k.1)).collect::<Vec<f64>>(), "VEC4", "rotation"),
                Channel::Position => {
                    let rest = sk.local(tr.bone);
                    (keys.iter().flat_map(|k| { let p = rest + k.1; [p.x, p.y, p.z] }).collect(), "VEC3", "translation")
                }
            };
            let a_o = buf.floats(&out, kind, keys.len(), false);
            samplers.push(json!({"input": a_t, "output": a_o, "interpolation": "LINEAR"}));
            channels.push(json!({"sampler": samplers.len() - 1, "target": {"node": first_joint + tr.bone, "path": path}}));
        }
        if !channels.is_empty() {
            // Godot loops an imported animation whose name ends in -loop (and drops the suffix)
            let name = if c.looped { format!("{}-loop", c.name) } else { c.name.clone() };
            anims.push(json!({"name": name, "samplers": samplers, "channels": channels, "extras": {"loop": c.looped, "length": c.length}}));
        }
    }
    let mut scene: Vec<usize> = (0..first_joint).collect();
    scene.extend(&roots);
    let mut doc = json!({
        "asset": {"version": "2.0", "generator": "GeoMeshy"},
        "scene": 0, "scenes": [{"nodes": scene}],
        "nodes": nodes, "meshes": meshes,
        "skins": [{"joints": (first_joint..first_joint + nb).collect::<Vec<_>>(), "inverseBindMatrices": a_ibm, "skeleton": roots[0]}],
        "materials": materials,
        "buffers": [{"byteLength": buf.bytes.len()}],
        "bufferViews": buf.views,
        "accessors": buf.accs,
    });
    if !anims.is_empty() {
        doc["animations"] = json!(anims);
    }
    pack_glb(doc, buf.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geomeshy_rig::{Clip, Skeleton, Track};

    #[test]
    fn skinned_glb_has_skin_joints_and_animation() {
        let mut s = Skeleton::default();
        s.add("raiz", "", Vec3::new(0.0, 0.0, 0.0), None).unwrap();
        s.add("ponta", "raiz", Vec3::new(0.0, 1.0, 0.0), None).unwrap();
        let clip = Clip {
            name: "balanca".into(),
            length: 1.0,
            looped: true,
            tracks: vec![
                Track { bone: 1, channel: Channel::Rotation, keys: vec![(0.0, Vec3::ZERO), (0.5, Vec3::new(0.0, 0.0, 30.0))] },
                Track { bone: 0, channel: Channel::Position, keys: vec![(0.0, Vec3::ZERO), (0.5, Vec3::new(0.0, 0.1, 0.0))] },
            ],
        };
        let rig = Rig { skeleton: s, clips: vec![clip], bind: vec![], power: 4.0 };
        let m = Mesh::new(vec![Vec3::ZERO, Vec3::new(0.1, 1.0, 0.0), Vec3::new(-0.1, 1.0, 0.0)], vec![[0, 1, 2]], [1.0, 0.5, 0.2]);
        let glb = to_glb_skinned(&m, &rig);
        let (doc, bin) = crate::unpack_glb(&glb).unwrap();
        assert_eq!(doc["skins"][0]["joints"], json!([1, 2]));
        assert_eq!(doc["nodes"][0]["skin"], 0);
        assert_eq!(doc["nodes"][1]["children"], json!([2]));
        assert_eq!(doc["nodes"][2]["translation"], json!([0.0, 1.0, 0.0]));
        let a = &doc["animations"][0];
        assert_eq!(a["name"], "balanca-loop");
        // one material per color, no vertex colors
        assert_eq!(doc["materials"].as_array().unwrap().len(), 1);
        assert!(doc["meshes"][0]["primitives"][0]["attributes"].get("COLOR_0").is_none());
        assert_eq!(a["channels"][0]["target"]["path"], "rotation");
        assert_eq!(a["channels"][1]["target"]["path"], "translation");
        // looping clip: first key repeated at t = 1
        let input = a["samplers"][0]["input"].as_u64().unwrap() as usize;
        assert_eq!(doc["accessors"][input]["max"], json!([1.0]));
        assert_eq!(doc["accessors"][input]["count"], 3);
        assert!(bin.len() % 4 == 0);
    }
}
