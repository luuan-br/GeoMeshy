//! Any script, whatever it builds: run it, summarize it, preview it as an image and export it.
//! Shared by the desktop app, its assistant and the MCP server.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use geomeshy_lang::Output;
use geomeshy_render::Style;
use geomeshy_sprite::Canvas;

/// Wall-clock limit for one script run.
pub const LIMIT: Duration = Duration::from_secs(120);

/// Run the source of the script at `path` (imports resolve next to it), with numeric
/// top-level constants overridden by `values`. Returns what it built and the seconds taken.
pub fn run_source(path: &Path, src: &str, values: &[(String, f64)]) -> Result<(Output, f64), String> {
    let base = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let geo = path.extension().is_some_and(|x| x == "geo");
    let src = geomeshy_lang::apply_params(src, values);
    let t = Instant::now();
    let out = geomeshy_lang::run_any(&src, Some(&base), geo, Some(LIMIT))?;
    Ok((out, t.elapsed().as_secs_f64()))
}

/// [`run_source`] on the file's own text.
pub fn run_file(path: &Path, values: &[(String, f64)]) -> Result<(Output, f64), String> {
    let src = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    run_source(path, &src, values).map_err(|e| format!("{}: {e}", path.display()))
}

fn style_of(m: &geomeshy_lang::Model) -> Style {
    m.meta.style.as_deref().and_then(Style::parse).unwrap_or(Style::Studio)
}

/// True for a model without triangles or an effect without emitters (a script just started).
pub fn is_empty(out: &Output) -> bool {
    match out {
        Output::Model(m) => m.mesh.is_empty(),
        Output::Effect(fx) => fx.emitters.is_empty(),
        Output::Sprites(list) => list.is_empty(),
    }
}

/// "model", "animated model", "sprites" or "particles".
pub fn kind(out: &Output) -> &'static str {
    match out {
        Output::Model(m) if m.rig.is_some() => "animated model",
        Output::Model(_) => "model",
        Output::Sprites(_) => "sprites",
        Output::Effect(_) => "particles",
    }
}

/// A PNG to look at: views of a model, one row of poses per clip of an animated model, the
/// sprites zoomed on green, or the particle flipbook zoomed on dark.
pub fn preview_png(out: &Output) -> Option<Vec<u8>> {
    if is_empty(out) {
        return None;
    }
    match out {
        Output::Model(m) if m.rig.as_ref().is_some_and(|r| !r.clips.is_empty()) => {
            crate::anim_sheet(m, style_of(m), 5).map(|i| i.encode_png())
        }
        Output::Model(m) => {
            let o = geomeshy_render::SheetOptions {
                views: ["front", "side", "three_quarter"].map(String::from).to_vec(),
                size: 380,
                title: m.meta.title.clone().unwrap_or_default(),
                style: style_of(m),
                ..Default::default()
            };
            geomeshy_render::sheet(&m.mesh, &o).ok().map(|i| i.encode_png())
        }
        Output::Sprites(list) => {
            let cells: Vec<Canvas> = list
                .iter()
                .take(6)
                .map(|it| {
                    let c = &it.canvas;
                    let z = (480 / c.w.max(c.h).max(1)).clamp(1, 10);
                    c.on_background(0x6b8e5a).zoom(z)
                })
                .collect();
            let rows: Vec<Vec<&Canvas>> = cells.iter().map(|c| vec![c]).collect();
            let sheet = Canvas::sheet(&rows);
            (sheet.w <= 2000 && sheet.h <= 2000).then(|| sheet.encode_png())
        }
        Output::Effect(fx) => {
            let z = (160 / fx.bake.size[1].max(1)).clamp(1, 6);
            let mut s = fx.bake().on_background(0x232833).zoom(z);
            if s.w > 1800 {
                s = s.crop(0, 0, 1800, s.h);
            }
            Some(s.encode_png())
        }
    }
}

/// One paragraph describing what was built (measurements, frames, clips).
pub fn summary(out: &Output, secs: f64) -> String {
    if is_empty(out) {
        return format!("The script ran in {secs:.2}s and builds an empty {} (nothing to show yet).", kind(out));
    }
    match out {
        Output::Model(m) => {
            let rep = geomeshy_validation::check::report(&m.mesh, m.meta.expect.as_ref())
                .map(|r| r.to_string())
                .unwrap_or_default();
            let anim = m.rig.as_ref().map_or(String::new(), |r| {
                let clips: Vec<String> = r
                    .clips
                    .iter()
                    .map(|c| format!("{} ({}s{})", c.name, c.length, if c.looped { ", loop" } else { "" }))
                    .collect();
                format!(
                    " Rig: {} bones, clips: {}. The preview shows each clip as a row of poses at the three-quarter view.",
                    r.skeleton.bones.len(),
                    clips.join(", ")
                )
            });
            format!("Built a model in {secs:.2}s. Report: {rep}.{anim}")
        }
        Output::Sprites(list) => {
            let items: Vec<String> = list
                .iter()
                .map(|it| {
                    let c = &it.canvas;
                    let a = it.anim.as_ref().map_or(String::new(), |a| {
                        format!(", {} rows x {} frames of {}x{} at {} fps", a.row_count(c), a.columns(c), a.frame[0], a.frame[1], a.fps)
                    });
                    format!("{} {}x{} px, {} colors{a}", if it.name.is_empty() { "sprite" } else { &it.name }, c.w, c.h, c.colors().len())
                })
                .collect();
            format!("Built {} sprite(s) in {secs:.2}s: {}. The preview shows them zoomed on green.", list.len(), items.join("; "))
        }
        Output::Effect(fx) => format!(
            "Built a particle effect in {secs:.2}s: {} emitter(s), {:.2}s {}, flipbook {} frames of {}x{} px (preview zoomed on dark).",
            fx.emitters.len(),
            fx.duration(),
            if fx.one_shot() { "one shot" } else { "loop" },
            fx.bake.frames,
            fx.bake.size[0],
            fx.bake.size[1]
        ),
    }
}

/// Write the final files of what `path` built into `out/` next to it (as the CLI does):
/// GLB/OBJ/STL/PNG/HTML/JSON for models (and `_anim.png` when animated), the Godot scene,
/// textures and flipbook for particles, PNGs, palette, JSON and SpriteFrames for sprites.
/// Returns the folder and the file names.
pub fn export(path: &Path, out: Output, secs: f64, zoom: usize) -> Result<(PathBuf, Vec<String>), String> {
    let stem = crate::stem(path);
    let dir = crate::default_out(path);
    let mut files = vec![];
    if is_empty(&out) {
        return Err("nothing to export: the script builds an empty result".into());
    }
    match out {
        Output::Model(mut m) => {
            if m.mesh.name.is_empty() {
                m.mesh.name = stem.clone();
            }
            crate::write_outputs(&m, &stem, &dir, secs)?;
            for ext in ["glb", "obj", "stl", "png", "html", "json"] {
                files.push(format!("{stem}.{ext}"));
            }
            if m.rig.as_ref().is_some_and(|r| !r.clips.is_empty()) {
                files.push(format!("{stem}_anim.png"));
            }
        }
        Output::Effect(mut fx) => {
            if fx.name == "fx" {
                fx.name = stem.clone();
            }
            files = geomeshy_fx::godot::export(&fx, &dir, &stem).map_err(|e| e.to_string())?;
        }
        Output::Sprites(list) => {
            files = geomeshy_sprite::anim::write_all(&list, &dir, &stem, zoom.clamp(1, 32), 0x6b8e5a)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok((dir, files))
}
