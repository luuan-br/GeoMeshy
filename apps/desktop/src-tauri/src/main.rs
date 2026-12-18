//! GeoMeshy Studio: o motor do GeoMeshy atrás de uma janela. O frontend manda o texto
//! do script; aqui ele roda em uma thread separada e a resposta volta em JSON. Bytes
//! grandes (GLB, PNG) ficam guardados e são pedidos à parte, sem passar por JSON.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

mod ia;

use geomeshy_lang::Output;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::ipc::Response;
use tauri::State;

const IGNORAR: [&str; 6] = ["out", "target", "node_modules", ".git", "dist", ".godot"];

#[derive(Default)]
struct Ultimo {
    glb: Vec<u8>,
    pngs: Vec<Vec<u8>>,
    /// Quadros da prévia de partículas (f32, ver `Effect::preview`).
    fx: Vec<u8>,
}

const FX_FPS: f64 = 30.0;

#[derive(Serialize)]
struct Arquivo {
    path: String,
    rel: String,
    kind: &'static str,
}

/// Arquivos de script (.rhai/.geo) da pasta do projeto, com caminho relativo.
#[tauri::command]
fn list_dir(dir: String) -> Result<Vec<Arquivo>, String> {
    fn walk(root: &Path, d: &Path, out: &mut Vec<Arquivo>, depth: usize) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        let mut items: Vec<_> = rd.flatten().collect();
        items.sort_by_key(|e| e.file_name());
        for e in items {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if p.is_dir() {
                if depth < 6 && !IGNORAR.contains(&name.as_str()) && !name.starts_with('.') {
                    walk(root, &p, out, depth + 1);
                }
                continue;
            }
            let kind = match p.extension().and_then(|x| x.to_str()) {
                Some("rhai") => "rhai",
                Some("geo") => "geo",
                _ => continue,
            };
            let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            out.push(Arquivo { path: p.to_string_lossy().to_string(), rel, kind });
        }
    }
    let root = PathBuf::from(&dir);
    if !root.is_dir() {
        return Err(format!("pasta não encontrada: {dir}"));
    }
    let mut out = Vec::new();
    walk(&root, &root, &mut out, 0);
    Ok(out)
}

#[tauri::command]
fn read_text(path: String) -> Result<String, String> {
    std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))
}

#[tauri::command]
fn write_text(path: String, text: String) -> Result<(), String> {
    if let Some(d) = Path::new(&path).parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, text).map_err(|e| format!("{path}: {e}"))
}

/// Data de modificação em ms (para recarregar quando outro programa edita o arquivo).
#[tauri::command]
fn mtime(path: String) -> u64 {
    std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[tauri::command]
fn params(src: String) -> Value {
    let p: Vec<Value> = geomeshy_lang::params(&src)
        .into_iter()
        .map(|p| json!({ "name": p.name, "value": p.value, "int": p.int, "line": p.line }))
        .collect();
    json!(p)
}

#[tauri::command]
fn apply_params(src: String, values: Vec<(String, f64)>) -> String {
    geomeshy_lang::apply_params(&src, &values)
}

fn rodar(path: &str, src: &str, values: &[(String, f64)]) -> Result<(Output, f64), String> {
    geomeshy_workflow::asset::run_source(Path::new(path), src, values)
}

fn glb_de(m: &geomeshy_lang::Model) -> Result<Vec<u8>, String> {
    if let Some(r) = &m.rig {
        return Ok(geomeshy_export::to_glb_skinned(&m.mesh, r));
    }
    if m.meta.materials.is_some() || m.meta.rig.is_some() {
        geomeshy_export::enrich_glb(&m.mesh, m.meta.materials.as_ref(), m.meta.rig.as_ref())
            .map_err(|e| e.to_string())
    } else {
        Ok(geomeshy_export::to_glb(&m.mesh))
    }
}

/// Roda o script e devolve um resumo; os bytes ficam em `Ultimo`.
#[tauri::command]
async fn build(
    path: String,
    src: String,
    values: Vec<(String, f64)>,
    ultimo: State<'_, Mutex<Ultimo>>,
) -> Result<Value, String> {
    let (res, bytes) = tauri::async_runtime::spawn_blocking(move || -> Result<(Value, Ultimo), String> {
        let (out, secs) = rodar(&path, &src, &values)?;
        if geomeshy_workflow::asset::is_empty(&out) {
            let what = match out {
                Output::Model(_) => "model",
                Output::Effect(_) => "fx",
                Output::Sprites(_) => "sprites",
            };
            return Ok((json!({ "kind": "vazio", "what": what, "seconds": secs }), Ultimo::default()));
        }
        Ok(match out {
            Output::Model(m) => {
                let rep = geomeshy_validation::check::report(&m.mesh, m.meta.expect.as_ref())
                    .map_err(|e| e.to_string())?;
                let glb = glb_de(&m)?;
                let rig = m.rig.as_ref().map(|r| json!({
                    "bones": r.skeleton.bones.len(),
                    "clips": r.clips.iter().map(|c| json!({ "name": c.name, "length": c.length, "loop": c.looped })).collect::<Vec<_>>(),
                }));
                let v = json!({
                    "kind": "model", "seconds": secs, "title": m.meta.title,
                    "notes": m.meta.notes, "report": rep, "glb_bytes": glb.len(), "rig": rig,
                });
                (v, Ultimo { glb, pngs: vec![], fx: vec![] })
            }
            Output::Sprites(list) => {
                let items: Vec<Value> = list
                    .iter()
                    .map(|it| {
                        let c = &it.canvas;
                        let anim = it.anim.as_ref().map(|a| json!({
                            "frame": a.frame, "fps": a.fps, "repeat": a.looped,
                            "rows": (0..a.row_count(c)).map(|r| a.row_name(r)).collect::<Vec<_>>(),
                            "columns": a.columns(c),
                        }));
                        json!({ "name": it.name, "w": c.w, "h": c.h, "colors": c.colors().len(), "anim": anim })
                    })
                    .collect();
                let pngs = list.iter().map(|it| it.canvas.encode_png()).collect();
                (json!({ "kind": "sprites", "seconds": secs, "items": items }), Ultimo { glb: vec![], pngs, fx: vec![] })
            }
            Output::Effect(fx) => {
                let (nframes, data) = fx.preview(FX_FPS);
                let bytes: Vec<u8> = data.iter().flat_map(|x| x.to_le_bytes()).collect();
                let mut pngs: Vec<Vec<u8>> = fx.emitters.iter().map(|e| e.texture_or_dot().encode_png()).collect();
                let sheet = fx.bake();
                pngs.push(sheet.encode_png());
                let (lo, hi) = fx.bounds();
                let ems: Vec<Value> = fx
                    .emitters
                    .iter()
                    .map(|e| json!({
                        "name": e.name, "amount": e.amount, "lifetime": e.lifetime, "one_shot": e.one_shot,
                        "blend": if e.blend == geomeshy_fx::Blend::Add { "add" } else { "mix" },
                        "frames": e.frames, "size": e.size,
                    }))
                    .collect();
                let b = &fx.bake;
                let v = json!({
                    "kind": "fx", "seconds": secs, "name": fx.name, "duration": fx.duration(),
                    "one_shot": fx.one_shot(), "fps": FX_FPS, "nframes": nframes, "emitters": ems,
                    "bounds": [lo, hi],
                    "flipbook": { "w": sheet.w, "h": sheet.h, "frames": b.frames, "fw": b.size[0], "fh": b.size[1] },
                });
                (v, Ultimo { glb: vec![], pngs, fx: bytes })
            }
        })
    })
    .await
    .map_err(|e| e.to_string())??;
    *ultimo.lock().unwrap() = bytes;
    Ok(res)
}

#[tauri::command]
fn last_glb(ultimo: State<'_, Mutex<Ultimo>>) -> Response {
    Response::new(ultimo.lock().unwrap().glb.clone())
}

#[tauri::command]
fn last_fx(ultimo: State<'_, Mutex<Ultimo>>) -> Response {
    Response::new(ultimo.lock().unwrap().fx.clone())
}

#[tauri::command]
fn last_png(i: usize, ultimo: State<'_, Mutex<Ultimo>>) -> Response {
    Response::new(ultimo.lock().unwrap().pngs.get(i).cloned().unwrap_or_default())
}

/// Grava as saídas na pasta `out/` ao lado do script (igual ao CLI) e devolve a pasta.
#[tauri::command]
async fn export(path: String, src: String, values: Vec<(String, f64)>, zoom: usize) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Value, String> {
        let (out, secs) = rodar(&path, &src, &values)?;
        let (dir, files) = geomeshy_workflow::asset::export(Path::new(&path), out, secs, zoom)?;
        Ok(json!({ "dir": dir.to_string_lossy(), "files": files }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Abre o Explorer na pasta (ou com o arquivo selecionado).
#[tauri::command]
fn reveal(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    let mut c = std::process::Command::new("explorer");
    if p.is_file() {
        c.arg(format!("/select,{}", p.display()));
    } else {
        c.arg(&p);
    }
    c.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Arquivo ou pasta passado ao abrir o app (por exemplo arrastado sobre o ícone).
#[tauri::command]
fn start_arg() -> Option<Value> {
    let a = std::env::args().nth(1)?;
    let p = std::fs::canonicalize(&a).ok()?;
    let s = p.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    if p.is_dir() {
        return Some(json!({ "dir": s }));
    }
    let dir = p.parent()?.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    Some(json!({ "dir": dir, "file": s }))
}

/// `geomeshy-studio mcp --workspace <pasta> [--allow-build]`: serve o MCP do GeoMeshy por stdio
/// (o mesmo servidor do CLI) em vez de abrir a janela.
fn modo_mcp(args: &[String]) -> std::process::ExitCode {
    let mut ws = None;
    let mut allow = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--workspace" => {
                ws = args.get(i + 1).cloned();
                i += 1;
            }
            "--allow-build" => allow = true,
            other => {
                eprintln!("mcp: opção desconhecida {other}; use --workspace <pasta> [--allow-build]");
                return std::process::ExitCode::from(2);
            }
        }
        i += 1;
    }
    let Some(ws) = ws else {
        eprintln!("mcp: informe --workspace <pasta>");
        return std::process::ExitCode::from(2);
    };
    let srv = match geomeshy_mcp::Server::new(Path::new(&ws), allow) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("mcp: {e}");
            return std::process::ExitCode::from(2);
        }
    };
    match srv.serve(std::io::stdin().lock(), std::io::stdout().lock()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mcp: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Comandos prontos para registrar o MCP com a pasta `dir` como área de trabalho.
#[tauri::command]
fn mcp_comando(dir: String) -> Result<Value, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    let args = ["mcp", "--workspace", dir.as_str(), "--allow-build"];
    let claude_code = format!("claude mcp add geomeshy -- \"{exe}\" mcp --workspace \"{dir}\" --allow-build");
    let desktop = json!({ "mcpServers": { "geomeshy": { "command": exe, "args": args } } });
    Ok(json!({ "exe": exe, "claude_code": claude_code, "claude_desktop": serde_json::to_string_pretty(&desktop).unwrap_or_default() }))
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("mcp") {
        return modo_mcp(&args[2..]);
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(Ultimo::default()))
        .manage(ia::Ia::default())
        .invoke_handler(tauri::generate_handler![
            list_dir, read_text, write_text, mtime, params, apply_params, build, last_glb, last_png, last_fx,
            export, reveal, start_arg, ia::ia_config, ia::ia_salvar_config, ia::ia_salvar_chave,
            ia::ia_limpar, ia::ia_parar, ia::ia_pedir, mcp_comando
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o GeoMeshy Studio");
    std::process::ExitCode::SUCCESS
}
