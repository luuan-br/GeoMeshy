//! Godot 4 export: a `.tscn` scene with one `GPUParticles3D` per emitter, its
//! `ParticleProcessMaterial`, color ramp, scale curve and a billboard quad with the
//! pixel texture (nearest filter). Textures are referenced by paths relative to the
//! scene, so the scene and its PNGs can be copied together anywhere in a project.

use std::fmt::Write;
use std::path::Path;

use geomeshy_sprite::Canvas;

use crate::{Blend, Effect, Emitter, Shape};

fn f(x: f64) -> String {
    let r = (x * 10_000.0).round() / 10_000.0;
    let s = format!("{r}");
    if s == "-0" { "0".into() } else { s }
}

fn v3(v: [f64; 3]) -> String {
    format!("Vector3({}, {}, {})", f(v[0]), f(v[1]), f(v[2]))
}

/// File-name-safe version of a name.
pub fn slug(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c.to_ascii_lowercase() } else { '_' })
        .collect();
    if t.is_empty() { "fx".into() } else { t }
}

/// Texture file name of emitter `i` for an effect saved as `stem`.
pub fn texture_name(stem: &str, e: &Emitter, i: usize) -> String {
    format!("{stem}_{i}_{}.png", slug(&e.name))
}

/// The `.tscn` text. Textures are expected next to the scene, named by [`texture_name`].
pub fn scene(fx: &Effect, stem: &str) -> String {
    let mut ext = String::new();
    let mut subs = String::new();
    let mut nodes = String::new();
    let (lo, hi) = fx.bounds();
    let pad = 0.25;
    let _ = writeln!(nodes, "[node name=\"{}\" type=\"Node3D\"]\n", slug(&fx.name));
    let mut n_res = 0;
    for (i, e) in fx.emitters.iter().enumerate() {
        n_res += 7;
        let id = |kind: &str| format!("{kind}_{i}");
        let _ = writeln!(
            ext,
            "[ext_resource type=\"Texture2D\" path=\"{}\" id=\"tex_{i}\"]\n",
            texture_name(stem, e, i)
        );

        // color over life
        let offs: Vec<String> = e.color.0.iter().map(|(t, _)| f(*t)).collect();
        let cols: Vec<String> = e
            .color
            .0
            .iter()
            .flat_map(|(_, c)| c.iter().map(|x| f(*x)))
            .collect();
        let _ = writeln!(
            subs,
            "[sub_resource type=\"Gradient\" id=\"{}\"]\noffsets = PackedFloat32Array({})\ncolors = PackedColorArray({})\n",
            id("Gradient"),
            offs.join(", "),
            cols.join(", ")
        );
        let _ = writeln!(
            subs,
            "[sub_resource type=\"GradientTexture1D\" id=\"{}\"]\ngradient = SubResource(\"{}\")\n",
            id("GradientTexture1D"),
            id("Gradient")
        );

        // size over life, normalized to 0..1 (the peak goes into scale)
        let peak = e.size_curve.max().max(1e-6);
        let pts: Vec<String> = e
            .size_curve
            .0
            .iter()
            .map(|(t, v)| format!("Vector2({}, {}), 0.0, 0.0, 1, 1", f(*t), f(v / peak)))
            .collect();
        let _ = writeln!(
            subs,
            "[sub_resource type=\"Curve\" id=\"{}\"]\n_data = [{}]\npoint_count = {}\n",
            id("Curve"),
            pts.join(", "),
            pts.len()
        );
        let _ = writeln!(
            subs,
            "[sub_resource type=\"CurveTexture\" id=\"{}\"]\ncurve = SubResource(\"{}\")\n",
            id("CurveTexture"),
            id("Curve")
        );

        // process material
        let mut m = String::new();
        let _ = writeln!(m, "[sub_resource type=\"ParticleProcessMaterial\" id=\"{}\"]", id("Process"));
        let _ = writeln!(m, "lifetime_randomness = {}", f(e.lifetime_randomness));
        match e.shape {
            Shape::Point => {
                let _ = writeln!(m, "emission_shape = 0");
            }
            Shape::Sphere { radius, surface } => {
                let _ = writeln!(m, "emission_shape = {}", if surface { 2 } else { 1 });
                let _ = writeln!(m, "emission_sphere_radius = {}", f(radius));
            }
            Shape::Box { extents } => {
                let _ = writeln!(m, "emission_shape = 3\nemission_box_extents = {}", v3(extents));
            }
            Shape::Ring { radius, inner, height } => {
                let _ = writeln!(
                    m,
                    "emission_shape = 6\nemission_ring_axis = Vector3(0, 1, 0)\nemission_ring_height = {}\nemission_ring_radius = {}\nemission_ring_inner_radius = {}",
                    f(height),
                    f(radius),
                    f(inner.min(radius))
                );
            }
        }
        let frames = e.frames[0] * e.frames[1];
        let (anim_lo, anim_hi) = if frames > 1 && e.anim_speed == 0.0 { (0.0, 1.0) } else { (0.0, 0.0) };
        let _ = writeln!(
            m,
            "direction = {}\nspread = {}\ninitial_velocity_min = {}\ninitial_velocity_max = {}\ngravity = {}\n\
             damping_min = {}\ndamping_max = {}\nradial_accel_min = {}\nradial_accel_max = {}\n\
             angle_min = {}\nangle_max = {}\nangular_velocity_min = {}\nangular_velocity_max = {}\n\
             scale_min = {}\nscale_max = {}\nscale_curve = SubResource(\"{}\")\ncolor_ramp = SubResource(\"{}\")\n\
             anim_speed_min = {}\nanim_speed_max = {}\nanim_offset_min = {}\nanim_offset_max = {}\n",
            v3(e.direction),
            f(e.spread.clamp(0.0, 180.0)),
            f(e.velocity[0]),
            f(e.velocity[1]),
            v3(e.gravity),
            f(e.damping[0]),
            f(e.damping[1]),
            f(e.radial_accel[0]),
            f(e.radial_accel[1]),
            f(e.angle[0]),
            f(e.angle[1]),
            f(e.spin[0]),
            f(e.spin[1]),
            f(e.scale[0] * peak),
            f(e.scale[1] * peak),
            id("CurveTexture"),
            id("GradientTexture1D"),
            f(e.anim_speed),
            f(e.anim_speed),
            f(anim_lo),
            f(anim_hi),
        );
        subs.push_str(&m);

        // draw pass: billboard quad
        let _ = writeln!(
            subs,
            "[sub_resource type=\"StandardMaterial3D\" id=\"{}\"]\ntransparency = 1\n{}shading_mode = 0\n\
             vertex_color_use_as_albedo = true\nalbedo_texture = ExtResource(\"tex_{i}\")\ntexture_filter = 0\n\
             billboard_mode = 3\nbillboard_keep_scale = true\nparticles_anim_h_frames = {}\n\
             particles_anim_v_frames = {}\nparticles_anim_loop = true\n",
            id("Material"),
            if e.blend == Blend::Add { "blend_mode = 1\n" } else { "" },
            e.frames[0],
            e.frames[1]
        );
        let _ = writeln!(
            subs,
            "[sub_resource type=\"QuadMesh\" id=\"{}\"]\nmaterial = SubResource(\"{}\")\nsize = Vector2({}, {})\n",
            id("Quad"),
            id("Material"),
            f(e.size),
            f(e.size)
        );

        let o = e.offset;
        let box_lo = [lo[0] - o[0] - pad, lo[1] - o[1] - pad, lo[2] - o[2] - pad];
        let box_sz = [hi[0] - lo[0] + 2.0 * pad, hi[1] - lo[1] + 2.0 * pad, hi[2] - lo[2] + 2.0 * pad];
        let _ = writeln!(
            nodes,
            "[node name=\"{}\" type=\"GPUParticles3D\" parent=\".\"]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, {}, {}, {})\n\
             amount = {}\nlifetime = {}\none_shot = {}\nexplosiveness = {}\n{}\
             visibility_aabb = AABB({}, {}, {}, {}, {}, {})\nprocess_material = SubResource(\"{}\")\ndraw_pass_1 = SubResource(\"{}\")\n",
            slug(&e.name),
            f(o[0]),
            f(o[1]),
            f(o[2]),
            e.amount,
            f(e.lifetime),
            e.one_shot,
            f(e.explosiveness),
            if e.one_shot { String::new() } else { format!("preprocess = {}\n", f(e.lifetime)) },
            f(box_lo[0]),
            f(box_lo[1]),
            f(box_lo[2]),
            f(box_sz[0]),
            f(box_sz[1]),
            f(box_sz[2]),
            id("Process"),
            id("Quad"),
        );
    }
    format!("[gd_scene load_steps={} format=3]\n\n{ext}{subs}{nodes}", n_res + 1)
}

/// Write the scene, the emitter textures, the flipbook and a zoomed flipbook preview into
/// `dir`. Returns the file names written.
pub fn export(fx: &Effect, dir: &Path, stem: &str) -> std::io::Result<Vec<String>> {
    std::fs::create_dir_all(dir)?;
    let mut files = vec![];
    let tscn = format!("{stem}.tscn");
    std::fs::write(dir.join(&tscn), scene(fx, stem))?;
    files.push(tscn);
    for (i, e) in fx.emitters.iter().enumerate() {
        let name = texture_name(stem, e, i);
        e.texture_or_dot().save(&dir.join(&name))?;
        files.push(name);
    }
    let sheet = fx.bake();
    let fb = format!("{stem}_flipbook.png");
    sheet.save(&dir.join(&fb))?;
    files.push(fb);
    let zoom = (256 / fx.bake.size[1].max(1)).clamp(1, 8);
    let fbz = format!("{stem}_flipbook_x{zoom}.png");
    preview(&sheet, zoom).save(&dir.join(&fbz))?;
    files.push(fbz);
    Ok(files)
}

/// The sheet on a dark background, zoomed, for review.
fn preview(sheet: &Canvas, zoom: usize) -> Canvas {
    sheet.on_background(0x232833).zoom(zoom)
}
