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
mod sprite_api;

pub use api::register;
pub use geomeshy_sprite::Canvas;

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
    let meta = read_meta(&scope)?;
    let call = |scope: &mut Scope, name: &str, args: Vec<Dynamic>| -> Result<Dynamic, String> {
        e.call_fn::<Dynamic>(scope, &ast, name, args)
            .map_err(fmt_err)
    };
    let mesh = call(&mut scope, "build", vec![])?
        .try_cast::<Mesh>()
        .ok_or("build() must return a mesh")?;
    let mut lods = Vec::new();
    if has_fn(&ast, "build_lods", 0) {
        let m = call(&mut scope, "build_lods", vec![])?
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
    let collision = if has_fn(&ast, "build_collision", 0) {
        Some(
            call(&mut scope, "build_collision", vec![])?
                .try_cast::<Mesh>()
                .ok_or("build_collision() must return a mesh")?,
        )
    } else {
        None
    };
    let extra = if has_fn(&ast, "extra_checks", 1) {
        Some(to_json(&call(
            &mut scope,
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
    })
}

/// Build the pixel sprites of a `.rhai` file: `fn build()` returns a sprite, a list of sprites
/// or a map name -> sprite. Names are empty for a single sprite and `00`, `01`... for a list.
pub fn load_sprites(path: &Path) -> Result<Vec<(String, Canvas)>, String> {
    let src = std::fs::read_to_string(path).map_err(|e| located(path, e))?;
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    run_sprites(&src, Some(&dir)).map_err(|e| located(path, e))
}

/// Sprites from source, like [`load_sprites`] without a file.
pub fn run_sprites(src: &str, base: Option<&Path>) -> Result<Vec<(String, Canvas)>, String> {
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
