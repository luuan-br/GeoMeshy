//! `geomeshy`: the GeoMeshy command line.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use geomeshy_render::{beauty, render, view_angles, RenderOptions, Style};
use geomeshy_validation::{critic, quality};
use geomeshy_workflow::{build, default_out, read_json, studio, summary, Run};
use serde_json::{json, Value};

const HELP: &str = "geomeshy — the 3D geometry engine built for AI agents

USAGE
  geomeshy build <model.geo|model.rhai>... [--out DIR]
      Build models: GLB/OBJ/STL, HTML viewer, PNG contact sheet, JSON checks.
  geomeshy eval <expression> -o <file.glb|obj|stl> [--png FILE]
      Evaluate a one-off expression, e.g. 'box(1, 0.6, 0.08).named(\"plate\")'.
  geomeshy render <model.geo|model.rhai> -o <file.png> [--view NAME|YAW,PITCH] [--size W[xH]]
                  [--style studio|toon] [--sun X,Y,Z] [--bg R,G,B]
  geomeshy beauty <model.geo|model.rhai> -o <file.png> [--yaw D] [--pitch D] [--size WxH]
      PBR presentation shot via headless Chrome/Edge (GEOMESHY_BROWSER).
  geomeshy sprite <sprites.rhai> [--out DIR] [--zoom N] [--bg 0xRRGGBB]
      Build pixel-art sprites: <name>.png (native, transparent), <name>_xN.png (zoomed preview),
      the palette (.gpl and .png), a JSON index and, for anim(...) sheets, a Godot SpriteFrames .tres.
  geomeshy fx <effect.rhai> [--out DIR]
      Build a particle effect: <name>.tscn (Godot 4 GPUParticles3D), one texture per emitter,
      <name>_flipbook.png (pixel sprite sheet) and a zoomed flipbook preview.
  geomeshy run <dir> init <plan.json>
  geomeshy run <dir> candidate <model.geo|model.rhai> [--change PART]... [--remove PART]...
  geomeshy run <dir> accept|reject <evidence>
  geomeshy run <dir> status|finish|studio
  geomeshy compare <before.json> <after.json> [--allow-change P]... [--allow-removal P]...
                   [--min-triangle-ratio R] [--out FILE]
  geomeshy critic <reference.png> <candidate.png> [--view NAME] [--landmarks FILE]
  geomeshy mcp --workspace <dir> [--allow-build]
  geomeshy --version | --help
";

struct Args {
    pos: Vec<String>,
    flags: Vec<(String, Option<String>)>,
}

impl Args {
    /// `--name value` pairs; listed `switches` take no value.
    fn parse(raw: &[String], switches: &[&str]) -> Result<Args, String> {
        let (mut pos, mut flags) = (Vec::new(), Vec::new());
        let mut it = raw.iter();
        while let Some(a) = it.next() {
            if let Some(name) = a
                .strip_prefix("--")
                .or_else(|| (a == "-o").then_some("out"))
            {
                if switches.contains(&name) {
                    flags.push((name.to_string(), None));
                } else {
                    let v = it.next().ok_or_else(|| format!("--{name} needs a value"))?;
                    flags.push((name.to_string(), Some(v.clone())));
                }
            } else {
                pos.push(a.clone());
            }
        }
        Ok(Args { pos, flags })
    }
    fn one(&self, k: &str) -> Option<&str> {
        self.flags
            .iter()
            .rev()
            .find(|f| f.0 == k)
            .and_then(|f| f.1.as_deref())
    }
    fn many(&self, k: &str) -> Vec<String> {
        self.flags
            .iter()
            .filter(|f| f.0 == k)
            .filter_map(|f| f.1.clone())
            .collect()
    }
    fn has(&self, k: &str) -> bool {
        self.flags.iter().any(|f| f.0 == k)
    }
    fn check(&self, allowed: &[&str]) -> Result<(), String> {
        match self.flags.iter().find(|f| !allowed.contains(&f.0.as_str())) {
            Some(f) => Err(format!("unknown option --{}", f.0)),
            None => Ok(()),
        }
    }
}

fn floats(s: &str, n: usize, what: &str) -> Result<Vec<f64>, String> {
    let v: Vec<f64> = s
        .split(',')
        .map(|x| x.trim().parse::<f64>())
        .collect::<Result<_, _>>()
        .map_err(|_| format!("{what}: expected {n} comma-separated numbers"))?;
    if v.len() != n {
        return Err(format!("{what}: expected {n} comma-separated numbers"));
    }
    Ok(v)
}

fn size(s: &str) -> Result<(usize, usize), String> {
    let parts: Vec<&str> = s.split(['x', 'X']).collect();
    let p = |x: &str| {
        x.trim()
            .parse::<usize>()
            .ok()
            .filter(|v| (16..=8192).contains(v))
            .ok_or_else(|| format!("bad size {s}"))
    };
    match parts.as_slice() {
        [a] => Ok((p(a)?, p(a)?)),
        [a, b] => Ok((p(a)?, p(b)?)),
        _ => Err(format!("bad size {s}")),
    }
}

fn print_json(v: &Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
}

fn cmd_build(a: &Args) -> Result<ExitCode, String> {
    a.check(&["out"])?;
    if a.pos.is_empty() {
        return Err("build: give at least one model file".into());
    }
    let mut failed = false;
    for p in &a.pos {
        let path = Path::new(p);
        let out = a
            .one("out")
            .map(PathBuf::from)
            .unwrap_or_else(|| default_out(path));
        match build(path, &out) {
            Ok((_, rep)) => {
                println!("{}", summary(path, &rep, &out));
                failed |= rep["checks"]
                    .as_object()
                    .is_some_and(|c| c.values().any(|v| v["ok"] != json!(true)));
            }
            Err(e) => {
                eprintln!("error: {e}");
                failed = true;
            }
        }
    }
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn cmd_eval(a: &Args) -> Result<ExitCode, String> {
    a.check(&["out", "png"])?;
    let src = a.pos.first().ok_or("eval: give an expression")?;
    let out = a.one("out").ok_or("eval: give -o <file>")?;
    let m = geomeshy_lang::eval_mesh(src)?;
    geomeshy_export::export(&m, Path::new(out)).map_err(|e| e.to_string())?;
    if let Some(png) = a.one("png") {
        geomeshy_render::sheet(&m, &Default::default())?
            .save(Path::new(png))
            .map_err(|e| e.to_string())?;
    }
    print_json(&geomeshy_validation::check::report(&m, None)?);
    Ok(ExitCode::SUCCESS)
}

fn load(path: &str) -> Result<geomeshy_lang::Model, String> {
    geomeshy_lang::load_model_limited(Path::new(path), Some(geomeshy_workflow::BUILD_LIMIT))
}

fn cmd_render(a: &Args) -> Result<ExitCode, String> {
    a.check(&["out", "view", "size", "style", "sun", "bg", "ss"])?;
    let m = load(a.pos.first().ok_or("render: give a model file")?)?;
    let mut o = RenderOptions::default();
    if let Some(v) = a.one("view") {
        o.view = match view_angles(v) {
            Some(x) => x,
            None => {
                let f = floats(v, 2, "--view")?;
                (f[0], f[1])
            }
        };
    }
    if let Some(s) = a.one("size") {
        o.size = size(s)?;
    }
    let style = a
        .one("style")
        .or(m.meta.style.as_deref())
        .unwrap_or("studio");
    o.style = Style::parse(style).ok_or("--style: studio or toon")?;
    if let Some(s) = a.one("sun") {
        let f = floats(s, 3, "--sun")?;
        o.sun = Some(geomeshy_core::Vec3::new(f[0], f[1], f[2]));
    }
    if let Some(b) = a.one("bg") {
        let f = floats(b, 3, "--bg")?;
        o.bg = Some([f[0], f[1], f[2]]);
    }
    if let Some(ss) = a.one("ss") {
        o.ss = ss
            .parse()
            .ok()
            .filter(|v| (1..=4).contains(v))
            .ok_or("--ss: 1 to 4")?;
    }
    let out = a.one("out").ok_or("render: give -o <file.png>")?;
    render(&m.mesh, &o)
        .save(Path::new(out))
        .map_err(|e| e.to_string())?;
    println!("{out}");
    Ok(ExitCode::SUCCESS)
}

fn cmd_beauty(a: &Args) -> Result<ExitCode, String> {
    a.check(&["out", "yaw", "pitch", "size", "fov", "dist"])?;
    let m = load(a.pos.first().ok_or("beauty: give a model file")?)?;
    let mut s = beauty::Shot::default();
    let f = |k: &str| {
        a.one(k)
            .map(|v| v.parse::<f64>().map_err(|_| format!("--{k}: number")))
    };
    if let Some(v) = f("yaw") {
        s.yaw = v?;
    }
    if let Some(v) = f("pitch") {
        s.pitch = v?;
    }
    if let Some(v) = a.one("size") {
        s.size = size(v)?;
    }
    for k in ["fov", "dist"] {
        if let Some(v) = f(k) {
            s.extra.insert(k.into(), json!(v?));
        }
    }
    let out = beauty::shot(
        &m.mesh,
        Path::new(a.one("out").ok_or("beauty: give -o <file.png>")?),
        &s,
    )?;
    println!("{}", out.display());
    Ok(ExitCode::SUCCESS)
}

fn cmd_run(a: &Args) -> Result<ExitCode, String> {
    a.check(&["change", "remove"])?;
    let (dir, cmd) = match a.pos.as_slice() {
        [d, c, ..] => (d, c.as_str()),
        _ => {
            return Err(
                "run: geomeshy run <dir> <init|candidate|accept|reject|status|finish|studio>"
                    .into(),
            )
        }
    };
    let run = Run::new(Path::new(dir));
    let arg = |what: &str| {
        a.pos
            .get(2)
            .cloned()
            .ok_or(format!("run {cmd}: give {what}"))
    };
    let result = match cmd {
        "init" => run.init(&read_json(Path::new(&arg("a plan file")?))?)?,
        "candidate" => {
            let changes = a.has("change").then(|| a.many("change"));
            run.candidate(Path::new(&arg("a model file")?), changes, a.many("remove"))?
        }
        "accept" | "reject" => run.decide(cmd == "accept", &arg("evidence")?)?,
        "status" => run.status()?,
        "finish" => run.finish()?,
        "studio" => json!({"studio": studio::generate(&run)?.display().to_string()}),
        _ => return Err(format!("run: unknown command {cmd}")),
    };
    print_json(&result);
    Ok(if cmd == "candidate" && result["ok"] != json!(true) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn cmd_compare(a: &Args) -> Result<ExitCode, String> {
    a.check(&["allow-change", "allow-removal", "min-triangle-ratio", "out"])?;
    let [before, after] = a.pos.as_slice() else {
        return Err("compare: give <before.json> <after.json>".into());
    };
    let q = |p: &str| -> Result<Value, String> { Ok(read_json(Path::new(p))?["quality"].clone()) };
    let scope = quality::Scope {
        allow_changes: a.has("allow-change").then(|| a.many("allow-change")),
        allow_removals: a.many("allow-removal"),
        min_triangle_ratio: a
            .one("min-triangle-ratio")
            .map(|v| v.parse().map_err(|_| "--min-triangle-ratio: number"))
            .transpose()?
            .unwrap_or(0.6),
    };
    let r = quality::compare_reports(&q(before)?, &q(after)?, &scope)?;
    if let Some(out) = a.one("out") {
        std::fs::write(
            out,
            serde_json::to_string_pretty(&r).unwrap_or_default() + "\n",
        )
        .map_err(|e| e.to_string())?;
    }
    print_json(&r);
    Ok(if r["ok"] == json!(true) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn cmd_critic(a: &Args) -> Result<ExitCode, String> {
    a.check(&["view", "landmarks"])?;
    let [reference, candidate] = a.pos.as_slice() else {
        return Err("critic: give <reference.png> <candidate.png>".into());
    };
    let lm = a
        .one("landmarks")
        .map(|p| read_json(Path::new(p)))
        .transpose()?
        .unwrap_or(json!({}));
    let r = critic::diagnose(
        Path::new(reference),
        Path::new(candidate),
        lm.get("reference"),
        lm.get("candidate"),
        a.one("view").unwrap_or("front"),
        &critic::Thresholds::default(),
    )?;
    print_json(&r);
    Ok(ExitCode::SUCCESS)
}

fn cmd_sprite(a: &Args) -> Result<ExitCode, String> {
    a.check(&["out", "zoom", "bg"])?;
    let file = a.pos.first().ok_or("sprite: give a sprite file")?;
    let path = Path::new(file);
    let zoom: usize = match a.one("zoom") {
        None => 8,
        Some(z) => z
            .parse()
            .ok()
            .filter(|n| (1..=64).contains(n))
            .ok_or("--zoom: a whole number from 1 to 64")?,
    };
    let bg = match a.one("bg") {
        None => 0x6b8e5a,
        Some(b) => u32::from_str_radix(b.trim_start_matches("0x").trim_start_matches('#'), 16)
            .map_err(|_| "--bg: a color like 0x6b8e5a")?,
    };
    let out = a
        .one("out")
        .map(PathBuf::from)
        .unwrap_or_else(|| path.parent().map(|d| d.join("out")).unwrap_or_else(|| PathBuf::from("out")));
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("sprite");
    let items = geomeshy_lang::load_sprite_items(path)?;
    let files = geomeshy_sprite::anim::write_all(&items, &out, stem, zoom, bg).map_err(|e| e.to_string())?;
    for it in &items {
        let c = &it.canvas;
        let anim = it.anim.as_ref().map_or(String::new(), |a| {
            format!(", {} x {} frames of {}x{} at {} fps", a.row_count(c), a.columns(c), a.frame[0], a.frame[1], a.fps)
        });
        println!("{}: {}x{}, {} colors{anim}", it.base(stem), c.w, c.h, c.colors().len());
    }
    println!("-> {}: {}", out.display(), files.join(", "));
    Ok(ExitCode::SUCCESS)
}

fn cmd_fx(a: &Args) -> Result<ExitCode, String> {
    a.check(&["out"])?;
    let path = Path::new(a.pos.first().ok_or("fx: give an effect file")?);
    let out = a
        .one("out")
        .map(PathBuf::from)
        .unwrap_or_else(|| path.parent().map(|d| d.join("out")).unwrap_or_else(|| PathBuf::from("out")));
    let fx = geomeshy_lang::load_effect(path)?;
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("fx");
    let files = geomeshy_fx::godot::export(&fx, &out, stem).map_err(|e| e.to_string())?;
    let n: usize = fx.emitters.iter().map(|e| e.amount).sum();
    println!(
        "{stem}: {} emitters, {n} particles, {:.2}s {} -> {}\n  {}",
        fx.emitters.len(),
        fx.duration(),
        if fx.one_shot() { "once" } else { "loop" },
        out.display(),
        files.join("\n  ")
    );
    Ok(ExitCode::SUCCESS)
}

fn cmd_mcp(a: &Args) -> Result<ExitCode, String> {
    a.check(&["workspace", "allow-build"])?;
    let ws = a.one("workspace").ok_or("mcp: give --workspace <dir>")?;
    let srv = geomeshy_mcp::Server::new(Path::new(ws), a.has("allow-build"))?;
    srv.serve(std::io::stdin().lock(), std::io::stdout().lock())
        .map_err(|e| e.to_string())?;
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = raw.first().cloned() else {
        eprint!("{HELP}");
        return ExitCode::from(2);
    };
    let rest = &raw[1..];
    let result = match cmd.as_str() {
        "--help" | "-h" | "help" => {
            print!("{HELP}");
            Ok(ExitCode::SUCCESS)
        }
        "--version" | "-V" => {
            println!("geomeshy {}", env!("CARGO_PKG_VERSION"));
            Ok(ExitCode::SUCCESS)
        }
        _ => {
            let switches: &[&str] = if cmd == "mcp" { &["allow-build"] } else { &[] };
            Args::parse(rest, switches).and_then(|a| match cmd.as_str() {
                "build" => cmd_build(&a),
                "eval" => cmd_eval(&a),
                "render" => cmd_render(&a),
                "beauty" => cmd_beauty(&a),
                "sprite" => cmd_sprite(&a),
                "fx" => cmd_fx(&a),
                "run" => cmd_run(&a),
                "compare" => cmd_compare(&a),
                "critic" => cmd_critic(&a),
                "mcp" => cmd_mcp(&a),
                _ => Err(format!("unknown command {cmd}; see geomeshy --help")),
            })
        }
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}
