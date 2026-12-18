//! Build pipeline and persistent modeling runs.
//!
//! `build` turns a model file into `<name>.glb/.obj/.stl`, `<name>.html` (viewer),
//! `<name>.png` (contact sheet) and `<name>.json` (checks). The agent looks at the
//! PNG and JSON, then edits. Port of `__main__.py`, `workflow.py` and `studio.py`.

pub mod asset;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use geomeshy_lang::Model;
use geomeshy_render::{sheet, SheetOptions, Style};
use geomeshy_validation::{check, quality};
use serde_json::{json, Value};

pub mod run;
pub mod studio;

pub use run::Run;

/// Longest a model script may run in a build.
pub const BUILD_LIMIT: Duration = Duration::from_secs(900);

fn io(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

/// File stem used for every output of a model.
pub fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model".into())
}

/// Build a model file and write exports, renders and the report into `out`.
pub fn build(path: &Path, out: &Path) -> Result<(Model, Value), String> {
    let t = Instant::now();
    let mut model = geomeshy_lang::load_model_limited(path, Some(BUILD_LIMIT))?;
    let secs = t.elapsed().as_secs_f64();
    let name = stem(path);
    if model.mesh.name.is_empty() {
        model.mesh.name = name.clone();
    }
    if model.mesh.is_empty() {
        return Err(format!(
            "{}: build() returned an empty mesh",
            path.display()
        ));
    }
    write_outputs(&model, &name, out, secs)
}

/// Write every output for an already-built model.
pub fn write_outputs(
    model: &Model,
    name: &str,
    out: &Path,
    build_seconds: f64,
) -> Result<(Model, Value), String> {
    std::fs::create_dir_all(out).map_err(io(out))?;
    let m = &model.mesh;
    let meta = &model.meta;
    let glb = if let Some(r) = &model.rig {
        Some(geomeshy_export::to_glb_skinned(m, r))
    } else if meta.materials.is_some() || meta.rig.is_some() {
        Some(
            geomeshy_export::enrich_glb(m, meta.materials.as_ref(), meta.rig.as_ref())
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    let file = |ext: &str| out.join(format!("{name}.{ext}"));
    match &glb {
        Some(b) => std::fs::write(file("glb"), b).map_err(io(&file("glb")))?,
        None => geomeshy_export::export(m, &file("glb")).map_err(|e| e.to_string())?,
    }
    for ext in ["obj", "stl"] {
        geomeshy_export::export(m, &file(ext)).map_err(|e| e.to_string())?;
    }
    let title = meta.title.clone().unwrap_or_else(|| name.to_string());
    geomeshy_export::html(m, &file("html"), &title, glb.as_deref()).map_err(|e| e.to_string())?;
    let style = match &meta.style {
        None => Style::Studio,
        Some(s) => Style::parse(s)
            .ok_or_else(|| format!("STYLE must be \"studio\" or \"toon\", not \"{s}\""))?,
    };
    let mut so = SheetOptions {
        title: title.clone(),
        notes: meta.notes.clone(),
        ruler: meta.ruler,
        style,
        ..Default::default()
    };
    if let Some(v) = &meta.views {
        so.views = v.clone();
    }
    sheet(m, &so)?
        .save(&file("png"))
        .map_err(io(&file("png")))?;
    if let Some(img) = anim_sheet(model, style, 6) {
        img.save(&out.join(format!("{name}_anim.png"))).map_err(io(&out.join(format!("{name}_anim.png"))))?;
    }

    let mut rep = check::report(m, meta.expect.as_ref())?;
    if let Some(extra) = &model.extra {
        rep["extra"] = extra.clone();
    }
    let mut q = quality::component_report(m);
    if let Some(comps) = q["components"].as_object_mut() {
        for (part, info) in comps.iter_mut() {
            if let Some(mat) = meta.materials.as_ref().and_then(|mm| mm.get(part)) {
                info["material"] = mat.clone();
            }
            if let Some(rig) = &meta.rig {
                if let Some(j) = rig.get("joints").and_then(|j| j.get(part)) {
                    info["joint"] = j.clone();
                }
                let tracks: Vec<Value> = rig
                    .get("animations")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .flat_map(|clip| {
                        clip["tracks"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|t| t["part"] == json!(part))
                            .map(move |t| json!({"clip": clip["name"], "track": t}))
                    })
                    .collect();
                if !tracks.is_empty() {
                    info["animation_tracks"] = json!(tracks);
                }
            }
        }
    }
    rep["quality"] = q;
    let mut exports = serde_json::Map::new();
    for (level, lod) in &model.lods {
        let f = format!("{name}_lod{level}.glb");
        geomeshy_export::export(lod, &out.join(&f)).map_err(|e| e.to_string())?;
        exports.insert(
            format!("lod{level}"),
            json!({"file": f, "triangles": lod.f.len()}),
        );
    }
    if let Some(c) = &model.collision {
        let f = format!("{name}_collision.glb");
        geomeshy_export::export(c, &out.join(&f)).map_err(|e| e.to_string())?;
        exports.insert(
            "collision".into(),
            json!({"file": f, "triangles": c.f.len()}),
        );
    }
    rep["asset_exports"] = Value::Object(exports);
    rep["build_seconds"] = json!((build_seconds * 100.0).round() / 100.0);
    write_json(&file("json"), &rep)?;
    Ok((model.clone(), rep))
}

/// One row per animation clip with `frames` poses at the three-quarter view, all at the same
/// scale, labeled with the clip and the time. `None` for a model without a rig or clips.
pub fn anim_sheet(model: &Model, style: Style, frames: usize) -> Option<geomeshy_render::Image> {
    let rig = model.rig.as_ref()?;
    if rig.clips.is_empty() {
        return None;
    }
    let (lo, hi) = model.mesh.bounds();
    let size = hi - lo;
    let center = (lo + hi) * 0.5;
    let half = (size.y.max(size.x).max(size.z) * 0.5 * 1.35).max(1e-3);
    let frames = frames.clamp(1, 12);
    let mut rows = vec![];
    for (ci, c) in rig.clips.iter().take(6).enumerate() {
        let n = if c.looped { frames } else { frames.max(2) - 1 };
        let mut imgs = vec![];
        let mut labels = vec![];
        for k in 0..frames {
            let t = c.length * k as f64 / n as f64;
            let posed = rig.pose(&model.mesh, ci, t.min(c.length));
            let o = geomeshy_render::RenderOptions {
                view: geomeshy_render::view_angles("three_quarter").unwrap_or((35.0, -15.0)),
                size: (200, 240),
                frame: Some((center, half)),
                style,
                ..Default::default()
            };
            imgs.push(geomeshy_render::render(&posed, &o));
            labels.push(format!("{} {:.2}s", c.name, t.min(c.length)));
        }
        rows.push(geomeshy_render::strip(&imgs, &labels, 240));
    }
    let w = rows.iter().map(|r| r.w).max()?;
    let h: usize = rows.iter().map(|r| r.h).sum();
    let mut out = geomeshy_render::Image::new(w, h, [0.14, 0.13, 0.11]);
    let mut y = 0;
    for r in &rows {
        out.paste(r, 0, y as i64);
        y += r.h;
    }
    Some(out)
}

/// Pretty JSON with a trailing newline, written atomically.
pub fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(
        ".write-{}-{}",
        std::process::id(),
        run::nonce_hex(8)
    ));
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())? + "\n";
    std::fs::write(&tmp, text).map_err(io(&tmp))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", path.display())
    })
}

pub fn read_json(path: &Path) -> Result<Value, String> {
    let s = std::fs::read_to_string(path).map_err(io(path))?;
    serde_json::from_str(&s).map_err(|e| format!("{}: {e}", path.display()))
}

/// One summary line per build, like the Python CLI.
pub fn summary(path: &Path, rep: &Value, out: &Path) -> String {
    let checks = rep["checks"].as_object();
    let ok = checks.is_none_or(|c| c.values().all(|v| v["ok"] == json!(true)));
    let mut s = format!(
        "{}: {} tris, {}, parts={}, open_edges={}, checks={} -> {}",
        path.file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default(),
        geomeshy_export::viewer::thousands(rep["triangles"].as_u64().unwrap_or(0) as usize),
        rep["size_m"],
        rep["parts"],
        rep["open_edges"],
        if ok { "OK" } else { "FAIL" },
        out.display()
    );
    if let Some(extra) = rep["extra"].as_object() {
        for (k, v) in extra {
            s += &format!("\n  {k}: {v}");
        }
    }
    for (k, c) in checks.into_iter().flatten() {
        if c["ok"] != json!(true) {
            s += &format!("\n  FAIL {k}: {} not in {}", c["value"], c["range"]);
        }
    }
    s
}

/// Default output folder: `<model dir>/out`.
pub fn default_out(model: &Path) -> PathBuf {
    model
        .parent()
        .map(|p| p.join("out"))
        .unwrap_or_else(|| PathBuf::from("out"))
}
