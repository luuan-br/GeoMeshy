//! GeoMeshy model host. File loading supports the compact static `.geo` language
//! and sandboxed Rhai scripts (`.rhai`); the inline `run_model` API evaluates Rhai.
//!
//! A model file defines `fn build()` returning a mesh, and may set top-level
//! constants read by the build pipeline (the same contract as the Python engine):
//!
//! ```rhai
//! const TITLE = "Robot arm";
//! const STYLE = "toon";                       // or "studio"
//! const EXPECT = #{ height: [0.8, 1.2] };      // checked ranges, meters
//! const RULER = 0.1;                           // tick unit on the sheet
//! const NOTES = ["what changed"];
//! const VIEWS = ["front", "side", "three_quarter"];
//! const MATERIALS = #{ base: #{ metallic: 0.7, roughness: 0.3 } };
//! const RIG = #{ joints: #{ arm: #{ parent: "base", pivot: [0, 0.2, 0] } }, animations: [] };
//!
//! fn build() { box(0.6, 0.2, 0.5).move(0, 0.1, 0).named("base") }
//! fn build_lods() { #{ "1": box(0.6, 1, 0.5) } }   // optional
//! fn build_collision() { box(0.6, 1, 0.5) }        // optional
//! fn extra_checks(m) { #{ } }                       // optional
//! ```
//!
//! Inside functions, read top-level constants with `global::NAME`. Other model files
//! in the same folder can be imported: `import "iter_01_blockout" as c1;` (their
//! constants must be `export const`). Scripts have no file, network or process access.

use std::path::{Path, PathBuf};

use std::time::{Duration, Instant};

use rhai::{Dynamic, Engine, Scope, AST};
use serde_json::Value;

use geomeshy_mesh::Mesh;

mod api;
mod declarative;
mod fx_api;
mod params;
mod rig_api;
mod sprite_api;

pub use api::register;
pub use params::{apply_params, params, Param};
pub use geomeshy_fx::Effect;
pub use geomeshy_sprite::{Canvas, SpriteItem};

/// Everything a model file declares.
#[derive(Clone, Debug, Default)]
pub struct Meta {
    pub title: Option<String>,
    pub expect: Option<Value>,
    pub ruler: Option<f64>,
    pub notes: Vec<String>,
    pub style: Option<String>,
    pub views: Option<Vec<String>>,
    pub materials: Option<Value>,
    pub rig: Option<Value>,
}

/// A built model.
#[derive(Clone, Debug)]
pub struct Model {
    pub mesh: Mesh,
    pub meta: Meta,
    /// (level, mesh) in ascending level order.
    pub lods: Vec<(String, Mesh)>,
    pub collision: Option<Mesh>,
    pub extra: Option<Value>,
    /// Skeleton, skin weights and animations, when `build()` returned `rig(...)`.
    pub rig: Option<geomeshy_rig::Rig>,
}

/// A fully configured sandboxed engine. `base` is the folder imports resolve from.
pub fn engine(base: Option<&Path>) -> Engine {
    engine_limited(base, None)
}

/// Like [`engine`], aborting scripts that run longer than `limit`.
pub fn engine_limited(base: Option<&Path>, limit: Option<Duration>) -> Engine {
    let mut e = Engine::new();
    if let Some(limit) = limit {
        let start = Instant::now();
        e.on_progress(move |ops| {
            if ops % 4096 == 0 && start.elapsed() > limit {
                Some(Dynamic::from(format!(
                    "model exceeded the {}s time limit",
                    limit.as_secs()
                )))
            } else {
                None
            }
        });
    }
    e.set_max_call_levels(256);
    e.set_max_expr_depths(256, 256);
    match base {
        Some(dir) => {
            let mut r = rhai::module_resolvers::FileModuleResolver::new_with_path(dir);
            r.enable_cache(true);
            e.set_module_resolver(r);
        }
        None => {
            e.set_module_resolver(rhai::module_resolvers::DummyModuleResolver::new());
        }
    }
    e.on_print(|s| eprintln!("{s}"));
    e.on_debug(|s, _, pos| eprintln!("[debug {pos}] {s}"));
    register(&mut e);
    sprite_api::register(&mut e);
    fx_api::register(&mut e);
    rig_api::register(&mut e);
    e
}

fn to_json(d: &Dynamic) -> Result<Value, String> {
    rhai::serde::from_dynamic::<Value>(d).map_err(|e| e.to_string())
}

fn scope_value(scope: &Scope, name: &str) -> Option<Dynamic> {
    scope.get_value::<Dynamic>(name).filter(|d| !d.is_unit())
}

fn read_meta(scope: &Scope) -> Result<Meta, String> {
    let s = |n: &str| -> Result<Option<String>, String> {
        scope_value(scope, n)
            .map(|d| {
                d.into_string()
                    .map_err(|t| format!("{n} must be a string, not {t}"))
            })
            .transpose()
    };
    let list = |n: &str| -> Result<Option<Vec<String>>, String> {
        scope_value(scope, n)
            .map(|d| {
                d.into_typed_array::<rhai::ImmutableString>()
                    .map(|a| a.into_iter().map(|x| x.to_string()).collect())
                    .map_err(|_| format!("{n} must be a list of strings"))
            })
            .transpose()
    };
    let ruler = match scope_value(scope, "RULER") {
        None => None,
        Some(d) => Some(api::num(&d).map_err(|_| "RULER must be a number".to_string())?),
    };
    Ok(Meta {
        title: s("TITLE")?,
        expect: scope_value(scope, "EXPECT")
            .map(|d| to_json(&d))
            .transpose()?,
        ruler,
        notes: list("NOTES")?.unwrap_or_default(),
        style: s("STYLE")?,
        views: list("VIEWS")?,
        materials: scope_value(scope, "MATERIALS")
            .map(|d| to_json(&d))
            .transpose()?,
        rig: scope_value(scope, "RIG").map(|d| to_json(&d)).transpose()?,
    })
}

/// Readable script error; termination by the time limit reports its reason.
fn fmt_err(err: Box<rhai::EvalAltResult>) -> String {
    let mut cur: &rhai::EvalAltResult = &err;
    loop {
        match cur {
            rhai::EvalAltResult::ErrorTerminated(token, _) => return token.to_string(),
            rhai::EvalAltResult::ErrorInFunctionCall(_, _, inner, _)
            | rhai::EvalAltResult::ErrorInModule(_, inner, _) => cur = inner,
            _ => return err.to_string(),
        }
    }
}

fn has_fn(ast: &AST, name: &str, params: usize) -> bool {
    ast.iter_functions()
        .any(|f| f.name == name && f.params.len() == params)
}

fn located(path: &Path, e: impl std::fmt::Display) -> String {
    format!("{}: {e}", path.display())
}

/// Load and build a `.geo` declaration or `.rhai` script from a file.
pub fn load_model(path: &Path) -> Result<Model, String> {
    load_model_limited(path, None)
}

/// [`load_model`] with a wall-clock limit for the script.
pub fn load_model_limited(path: &Path, limit: Option<Duration>) -> Result<Model, String> {
    let src = std::fs::read_to_string(path).map_err(|e| located(path, e))?;
    if path.extension().is_some_and(|ext| ext == "geo") {
        return declarative::run(&src).map_err(|e| located(path, e));
    }
    let dir = path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = if dir.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        dir
    };
    run_model_limited(&src, Some(&dir), limit).map_err(|e| located(path, e))
}

/// Signatures of every function and method scripts can call (GeoMeshy's own API, without
/// Rhai's standard library), sorted. Used to tell an assistant what exists.
pub fn api_signatures() -> Vec<String> {
    let mut v: Vec<String> = engine(None)
        .gen_fn_signatures(false)
        .into_iter()
        .filter(|s| !s.starts_with("get$") && !s.starts_with("set$") && !s.contains("to_debug"))
        .map(|s| tidy_signature(&s))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// `move(_: &mut Mesh, _: types::dynamic::Dynamic) -> core::result::Result<geomeshy_mesh::Mesh, ...>`
/// becomes `move(&mut Mesh, any) -> Mesh`.
fn tidy_signature(s: &str) -> String {
    let Some(open) = s.find('(') else { return s.to_string() };
    let (name, rest) = s.split_at(open);
    let rest = rest
        .replace(",alloc::boxed::Box<rhai::types::error::EvalAltResult>>", "")
        .replace("core::result::Result<", "")
        .replace("types::dynamic::Dynamic", "any")
        .replace("_: ", "");
    // keep only the last segment of paths such as geomeshy_mesh::Mesh
    let mut out = String::new();
    let mut word = String::new();
    let flush = |w: &mut String, out: &mut String| {
        out.push_str(w.rsplit("::").next().unwrap_or(w));
        w.clear();
    };
    for c in rest.chars() {
        if c.is_alphanumeric() || c == '_' || c == ':' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    format!("{name}{out}")
}

/// Build a model from source. `base` is the folder for `import`; `None` disables imports.
pub fn run_model(src: &str, base: Option<&Path>) -> Result<Model, String> {
    run_model_limited(src, base, None)
}

pub fn run_model_limited(
    src: &str,
    base: Option<&Path>,
    limit: Option<Duration>,
) -> Result<Model, String> {
    let e = engine_limited(base, limit);
    let ast = e.compile(src).map_err(|err| err.to_string())?;
    if !has_fn(&ast, "build", 0) {
        return Err("model must define fn build()".into());
    }
    let mut scope = Scope::new();
    e.run_ast_with_scope(&mut scope, &ast).map_err(fmt_err)?;
    let out = e.call_fn::<Dynamic>(&mut scope, &ast, "build", ()).map_err(fmt_err)?;
    if let Some(r) = out.clone().try_cast::<rig_api::Rigged>() {
        return finish_model(&e, &ast, &mut scope, r.mesh, Some(r.rig));
    }
    let mesh = out.try_cast::<Mesh>().ok_or("build() must return a mesh")?;
    finish_model(&e, &ast, &mut scope, mesh, None)
}

/// Read the metadata and the optional entry points of a script whose `build()` already ran.
fn finish_model(
    e: &Engine,
    ast: &AST,
    scope: &mut Scope,
    mesh: Mesh,
    rig: Option<geomeshy_rig::Rig>,
) -> Result<Model, String> {
    let meta = read_meta(scope)?;
    let call = |scope: &mut Scope, name: &str, args: Vec<Dynamic>| -> Result<Dynamic, String> {
        e.call_fn::<Dynamic>(scope, ast, name, args)
            .map_err(fmt_err)
    };
    let mut lods = Vec::new();
    if has_fn(ast, "build_lods", 0) {
        let m = call(scope, "build_lods", vec![])?
            .try_cast::<rhai::Map>()
            .ok_or("build_lods() must return a map: level -> mesh")?;
        for (k, v) in m {
            let level = k.to_string();
            if level.is_empty() || !level.chars().all(|c| c.is_ascii_digit()) {
                return Err("LOD level must be numeric".into());
            }
            lods.push((
                level,
                v.try_cast::<Mesh>()
                    .ok_or("build_lods() values must be meshes")?,
            ));
        }
        lods.sort_by_key(|(l, _)| l.parse::<u64>().unwrap_or(u64::MAX));
    }
    let collision = if has_fn(ast, "build_collision", 0) {
        Some(
            call(scope, "build_collision", vec![])?
                .try_cast::<Mesh>()
                .ok_or("build_collision() must return a mesh")?,
        )
    } else {
        None
    };
    let extra = if has_fn(ast, "extra_checks", 1) {
        Some(to_json(&call(
            scope,
            "extra_checks",
            vec![Dynamic::from(mesh.clone())],
        )?)?)
    } else {
        None
    };
    Ok(Model {
        mesh,
        meta,
        lods,
        collision,
        extra,
        rig,
    })
}

/// What a script produced: a 3D model, pixel sprites or a particle effect. Decided by the
/// value `build()` returns.
#[derive(Clone, Debug)]
pub enum Output {
    Model(Box<Model>),
    Sprites(Vec<SpriteItem>),
    Effect(Box<Effect>),
}

/// Run a `.rhai` or `.geo` source and return whatever it builds, without knowing the kind
/// in advance (used by the desktop app). `base` is the folder imports resolve from.
pub fn run_any(
    src: &str,
    base: Option<&Path>,
    geo: bool,
    limit: Option<Duration>,
) -> Result<Output, String> {
    if geo {
        return declarative::run(src).map(|m| Output::Model(Box::new(m)));
    }
    let e = engine_limited(base, limit);
    let ast = e.compile(src).map_err(|err| err.to_string())?;
    if !has_fn(&ast, "build", 0) {
        return Err("the script must define fn build()".into());
    }
    let mut scope = Scope::new();
    e.run_ast_with_scope(&mut scope, &ast).map_err(fmt_err)?;
    let out = e
        .call_fn::<Dynamic>(&mut scope, &ast, "build", ())
        .map_err(fmt_err)?;
    if out.is::<Mesh>() {
        let mesh = out.cast::<Mesh>();
        return finish_model(&e, &ast, &mut scope, mesh, None).map(|m| Output::Model(Box::new(m)));
    }
    if let Some(r) = out.clone().try_cast::<rig_api::Rigged>() {
        return finish_model(&e, &ast, &mut scope, r.mesh, Some(r.rig)).map(|m| Output::Model(Box::new(m)));
    }
    if let Some(fx) = fx_api::collect(&out, "fx") {
        return fx.map(|f| Output::Effect(Box::new(f)));
    }
    sprite_api::collect(out).map(Output::Sprites).map_err(|_| {
        "build() must return a mesh, rig(...), sprites (one, a list or a map name -> sprite) \
         or particles (particles(...), a list of them or effect(...))"
            .into()
    })
}

/// Build the pixel sprites of a `.rhai` file: `fn build()` returns a sprite or `anim(...)`, a
/// list of them or a map name -> sprite. Names are empty for a single sprite and `00`, `01`...
/// for a list.
pub fn load_sprite_items(path: &Path) -> Result<Vec<SpriteItem>, String> {
    let src = std::fs::read_to_string(path).map_err(|e| located(path, e))?;
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    run_sprite_items(&src, Some(&dir)).map_err(|e| located(path, e))
}

/// Sprites from source, like [`load_sprite_items`] without a file.
pub fn run_sprite_items(src: &str, base: Option<&Path>) -> Result<Vec<SpriteItem>, String> {
    let e = engine_limited(base, Some(Duration::from_secs(120)));
    let ast = e.compile(src).map_err(|err| err.to_string())?;
    if !has_fn(&ast, "build", 0) {
        return Err("sprite file must define fn build()".into());
    }
    let mut scope = Scope::new();
    e.run_ast_with_scope(&mut scope, &ast).map_err(fmt_err)?;
    let out = e
        .call_fn::<Dynamic>(&mut scope, &ast, "build", ())
        .map_err(fmt_err)?;
    sprite_api::collect(out)
}

/// Sprites as `(name, canvas)` pairs (animation data dropped).
pub fn load_sprites(path: &Path) -> Result<Vec<(String, Canvas)>, String> {
    Ok(load_sprite_items(path)?.into_iter().map(|i| (i.name, i.canvas)).collect())
}

/// Sprites from source as `(name, canvas)` pairs.
pub fn run_sprites(src: &str, base: Option<&Path>) -> Result<Vec<(String, Canvas)>, String> {
    Ok(run_sprite_items(src, base)?.into_iter().map(|i| (i.name, i.canvas)).collect())
}

/// Build the particle effect of a `.rhai` file; it is named after the file.
pub fn load_effect(path: &Path) -> Result<Effect, String> {
    let src = std::fs::read_to_string(path).map_err(|e| located(path, e))?;
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    match run_any(&src, Some(&dir), false, Some(Duration::from_secs(120))).map_err(|e| located(path, e))? {
        Output::Effect(mut fx) => {
            if fx.name == "fx" {
                fx.name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            }
            Ok(*fx)
        }
        _ => Err(format!("{}: build() must return particles or an effect", path.display())),
    }
}

/// Evaluate an expression or script and return the mesh it produces (for quick
/// one-off geometry from the CLI or MCP).
pub fn eval_mesh(src: &str) -> Result<Mesh, String> {
    let e = engine_limited(None, Some(Duration::from_secs(300)));
    e.eval::<Dynamic>(src)
        .map_err(fmt_err)?
        .try_cast::<Mesh>()
        .ok_or_else(|| "script must evaluate to a mesh".into())
}

#[cfg(test)]
mod tests;
