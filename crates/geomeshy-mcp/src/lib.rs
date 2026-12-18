//! Local MCP server (stdio, newline-delimited JSON-RPC 2.0). Only run it against a
//! trusted workspace.
//!
//! By default it only exposes reading: runs, the workspace's scripts and the API reference.
//! `allow_build` enables writing scripts, building them (any kind: 3D models, animated
//! models, pixel sprites, particle effects; the result comes back with a preview image),
//! exporting their final files and mutating local modeling runs. Scripts are sandboxed Rhai
//! (no file, network or process access), but builds still write artifacts inside the workspace.

use std::io::{BufRead, Write};
use std::path::{Component, Path, PathBuf};

use geomeshy_workflow::{asset, read_json, studio, Run};
use serde_json::{json, Value};

pub const PROTOCOL: &str = "2025-06-18";

const SKIP: [&str; 6] = ["out", "target", "node_modules", ".git", "dist", ".godot"];

fn reference(topic: &str) -> Result<String, String> {
    let functions = || format!("# Every script function (generated from the engine)\n\n```\n{}\n```\n", geomeshy_lang::api_signatures().join("\n"));
    Ok(match topic {
        "functions" => functions(),
        "guide" => format!("{}\n\n{}", include_str!("../../../SKILL.md"), include_str!("../../../METHOD.md")),
        "geo" => include_str!("../../../docs/geo-language.md").into(),
        "sprites" => include_str!("../../../docs/sprites.md").into(),
        "particles" => include_str!("../../../docs/particles.md").into(),
        "animation" => include_str!("../../../docs/animation.md").into(),
        "all" | "" => ["guide", "geo", "sprites", "particles", "animation", "functions"]
            .iter()
            .map(|t| reference(t))
            .collect::<Result<Vec<_>, _>>()?
            .join("\n\n---\n\n"),
        other => return Err(format!("unknown topic `{other}`: all, guide, functions, geo, sprites, particles, animation")),
    })
}

fn is_script(p: &Path) -> bool {
    matches!(p.extension().and_then(|x| x.to_str()), Some("rhai" | "geo"))
}

/// `{"NAME": number}` -> constant overrides.
fn params(a: &Value) -> Result<Vec<(String, f64)>, String> {
    let Some(m) = a.get("params") else { return Ok(vec![]) };
    let m = m.as_object().ok_or("params: give an object {\"NAME\": number}")?;
    m.iter()
        .map(|(k, v)| v.as_f64().map(|x| (k.clone(), x)).ok_or_else(|| format!("params.{k}: give a number")))
        .collect()
}

pub struct Server {
    root: PathBuf,
    allow_build: bool,
}

fn tool(name: &str, description: &str, props: Value, required: &[&str]) -> Value {
    json!({"name": name, "description": description,
           "inputSchema": {"type": "object", "properties": props, "required": required, "additionalProperties": false}})
}

impl Server {
    pub fn new(workspace: &Path, allow_build: bool) -> Result<Server, String> {
        let root = std::fs::canonicalize(workspace)
            .map_err(|e| format!("{}: {e}", workspace.display()))?;
        if !root.is_dir() {
            return Err("workspace must be a directory".into());
        }
        Ok(Server { root, allow_build })
    }

    /// Resolve a workspace-relative path; reject absolute paths and escapes.
    pub fn scoped(&self, path: &str) -> Result<PathBuf, String> {
        let rel = Path::new(path);
        if rel.is_absolute()
            || rel
                .components()
                .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return Err("use workspace-relative paths without '..'".into());
        }
        let full = self.root.join(rel);
        // existing paths (and symlinks) must still resolve inside the workspace
        let mut probe = full.clone();
        while !probe.exists() {
            if !probe.pop() {
                break;
            }
        }
        let real = std::fs::canonicalize(&probe).map_err(|e| e.to_string())?;
        if !real.starts_with(&self.root) {
            return Err("path escapes workspace".into());
        }
        Ok(full)
    }

    pub fn tools(&self) -> Vec<Value> {
        let s = json!({"type": "string"});
        let list = json!({"type": "array", "items": {"type": "string"}});
        let params = json!({"type": "object", "description": "Optional overrides of the script's numeric top-level constants, e.g. {\"RAIO\": 0.4}", "additionalProperties": {"type": "number"}});
        let mut t = vec![
            tool(
                "run_status",
                "Inspect the accepted and pending revisions of a local run.",
                json!({"run": s}),
                &["run"],
            ),
            tool(
                "inspect_revision",
                "Read the geometric report and diagnostics for a revision.",
                json!({"run": s, "revision": s}),
                &["run", "revision"],
            ),
            tool(
                "list_scripts",
                "List the .rhai and .geo scripts in the workspace (or in a folder of it).",
                json!({"folder": s}),
                &[],
            ),
            tool("read_script", "Read a script of the workspace.", json!({"path": s}), &["path"]),
            tool(
                "api_reference",
                "GeoMeshy's guides and the list of every script function. Topics: all (default), guide, functions, geo, sprites, particles, animation. Read it before writing a script.",
                json!({"topic": s}),
                &[],
            ),
        ];
        if self.allow_build {
            t.extend([
                tool(
                    "write_script",
                    "Create or replace a .rhai or .geo script in the workspace with the complete text. The GeoMeshy Studio app reloads an open file when it changes.",
                    json!({"path": s, "content": s}),
                    &["path", "content"],
                ),
                tool(
                    "build",
                    "Run a script and return what it built: a 3D model, an animated model, pixel sprites or a particle effect, with measurements and a preview image (views of a model, poses per animation clip, zoomed sprites or the particle flipbook). Writes no files.",
                    json!({"path": s, "params": params}),
                    &["path"],
                ),
                tool(
                    "export",
                    "Build a script and write its final files to out/ next to it: GLB/OBJ/STL/PNG/JSON for models (skinned GLB and pose sheet when animated), Godot .tscn + textures + flipbook for particles, PNGs + palette + Godot SpriteFrames .tres for sprites.",
                    json!({"path": s, "params": params, "zoom": {"type": "integer", "description": "Zoom of the sprite preview PNGs (default 8)"}}),
                    &["path"],
                ),
                tool("init_run", "Initialize a new run from a workspace-relative JSON plan.", json!({"run": s, "plan": s}), &["run", "plan"]),
                tool(
                    "build_candidate",
                    "Build a .geo or .rhai model and validate the candidate geometry against the plan and the accepted revision.",
                    json!({"run": s, "model": s, "changes": list, "removals": list}),
                    &["run", "model"],
                ),
                tool("decide_candidate", "Accept or reject after visual review; a failed gate cannot be accepted.", json!({"run": s, "accept": {"type": "boolean"}, "evidence": s}), &["run", "accept", "evidence"]),
                tool("finish_run", "Finish after every planned component is present.", json!({"run": s}), &["run"]),
                tool("open_studio", "Generate the local static inspector and return its file path.", json!({"run": s}), &["run"]),
            ]);
        }
        t
    }

    /// Workspace-relative display path.
    fn rel(&self, p: &Path) -> String {
        p.strip_prefix(&self.root).unwrap_or(p).to_string_lossy().replace('\\', "/")
    }

    fn list_scripts(&self, folder: &Path) -> Vec<String> {
        fn walk(s: &Server, d: &Path, out: &mut Vec<String>, depth: usize) {
            let Ok(rd) = std::fs::read_dir(d) else { return };
            let mut items: Vec<_> = rd.flatten().collect();
            items.sort_by_key(|e| e.file_name());
            for e in items {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if p.is_dir() {
                    if depth < 6 && !SKIP.contains(&name.as_str()) && !name.starts_with('.') {
                        walk(s, &p, out, depth + 1);
                    }
                } else if is_script(&p) {
                    out.push(s.rel(&p));
                }
            }
        }
        let mut out = vec![];
        walk(self, folder, &mut out, 0);
        out
    }

    /// Result value and, for `build`, a PNG preview.
    fn call(&self, name: &str, a: &Value) -> Result<(Value, Option<Vec<u8>>), String> {
        let s = |k: &str| {
            a.get(k)
                .and_then(Value::as_str)
                .ok_or_else(|| format!("missing string argument \"{k}\""))
        };
        let list = |k: &str| -> Option<Vec<String>> {
            a.get(k).and_then(Value::as_array).map(|v| {
                v.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
        };
        let run = || -> Result<Run, String> { Ok(Run::new(&self.scoped(s("run")?)?)) };
        let builds = [
            "write_script",
            "build",
            "export",
            "init_run",
            "build_candidate",
            "decide_candidate",
            "finish_run",
            "open_studio",
        ];
        if builds.contains(&name) && !self.allow_build {
            return Err("this server is read-only; start it with --allow-build".into());
        }
        let script = |k: &str| -> Result<PathBuf, String> {
            let p = self.scoped(s(k)?)?;
            if !is_script(&p) {
                return Err(format!("{}: scripts end in .rhai or .geo", s(k)?));
            }
            Ok(p)
        };
        match name {
            "list_scripts" => {
                let folder = match a.get("folder").and_then(Value::as_str) {
                    Some(f) if !f.is_empty() => self.scoped(f)?,
                    _ => self.root.clone(),
                };
                return Ok((json!({"scripts": self.list_scripts(&folder)}), None));
            }
            "read_script" => {
                let p = script("path")?;
                let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", self.rel(&p)))?;
                return Ok((json!({"path": self.rel(&p), "content": text}), None));
            }
            "api_reference" => {
                let topic = a.get("topic").and_then(Value::as_str).unwrap_or("all");
                return Ok((json!(reference(topic)?), None));
            }
            "write_script" => {
                let p = script("path")?;
                let text = s("content")?;
                if let Some(d) = p.parent() {
                    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
                }
                std::fs::write(&p, text).map_err(|e| e.to_string())?;
                return Ok((json!({"written": self.rel(&p), "bytes": text.len()}), None));
            }
            "build" => {
                let p = script("path")?;
                let (out, secs) = asset::run_file(&p, &params(a)?)?;
                let png = asset::preview_png(&out);
                let v = json!({"path": self.rel(&p), "kind": asset::kind(&out), "seconds": (secs * 100.0).round() / 100.0,
                               "summary": asset::summary(&out, secs)});
                return Ok((v, png));
            }
            "export" => {
                let p = script("path")?;
                let zoom = a.get("zoom").and_then(Value::as_u64).unwrap_or(8) as usize;
                let (out, secs) = asset::run_file(&p, &params(a)?)?;
                let kind = asset::kind(&out);
                let (dir, files) = asset::export(&p, out, secs, zoom)?;
                return Ok((json!({"kind": kind, "folder": self.rel(&dir), "files": files}), None));
            }
            _ => {}
        }
        let v = match name {
            "run_status" => run()?.status(),
            "inspect_revision" => {
                let r = run()?;
                let rev = s("revision")?;
                Ok(json!({"metadata": r.metadata(rev)?, "report": r.report(rev)?}))
            }
            "init_run" => run()?.init(&read_json(&self.scoped(s("plan")?)?)?),
            "build_candidate" => run()?.candidate(
                &self.scoped(s("model")?)?,
                list("changes"),
                list("removals").unwrap_or_default(),
            ),
            "decide_candidate" => run()?.decide(
                a.get("accept")
                    .and_then(Value::as_bool)
                    .ok_or("missing boolean \"accept\"")?,
                s("evidence")?,
            ),
            "finish_run" => run()?.finish(),
            "open_studio" => Ok(json!(studio::generate(&run()?)?.display().to_string())),
            _ => Err(format!("unknown tool: {name}")),
        }?;
        Ok((v, None))
    }

    /// Handle one JSON-RPC message; `None` for notifications.
    pub fn handle(&self, msg: &Value) -> Option<Value> {
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let result = match method {
            "initialize" => {
                let version = msg["params"]["protocolVersion"]
                    .as_str()
                    .unwrap_or(PROTOCOL)
                    .to_string();
                Ok(
                    json!({"protocolVersion": version, "capabilities": {"tools": {"listChanged": false}},
                          "serverInfo": {"name": "GeoMeshy", "version": env!("CARGO_PKG_VERSION")},
                          "instructions": "GeoMeshy makes game art as code: 3D models (.rhai/.geo), animated models, pixel sprites and particle effects for Godot 4. Read api_reference before writing a script; write_script then build to see the result as an image; fix what looks wrong; export for the final files. Paths are workspace-relative. Modeling runs (init_run...) track versioned revisions of one model."}),
                )
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": self.tools()})),
            "tools/call" => {
                let name = msg["params"]["name"].as_str().unwrap_or("");
                let args = msg["params"].get("arguments").cloned().unwrap_or(json!({}));
                Ok(match self.call(name, &args) {
                    Ok((v, png)) => {
                        let text = match &v {
                            Value::String(t) => t.clone(),
                            _ => serde_json::to_string_pretty(&v).unwrap_or_default(),
                        };
                        let mut content = vec![json!({"type": "text", "text": text})];
                        if let Some(png) = png {
                            content.push(json!({"type": "image", "data": geomeshy_export::base64(&png), "mimeType": "image/png"}));
                        }
                        json!({"content": content, "structuredContent": if v.is_object() { v } else { json!({"result": v}) }, "isError": false})
                    }
                    Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
                })
            }
            m if m.starts_with("notifications/") => return None,
            _ => Err(json!({"code": -32601, "message": format!("method not found: {method}")})),
        };
        let id = id?;
        Some(match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
        })
    }

    /// Serve until stdin closes.
    pub fn serve(&self, input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
        for line in input.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let reply = match serde_json::from_str::<Value>(&line) {
                Ok(msg) => self.handle(&msg),
                Err(e) => Some(
                    json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}}),
                ),
            };
            if let Some(r) = reply {
                writeln!(output, "{r}")?;
                output.flush()?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_WS: AtomicU64 = AtomicU64::new(0);

    fn ws() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "gm-mcp-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_WS.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn protocol_and_scope() {
        let d = ws();
        let ro = Server::new(&d, false).unwrap();
        let init = ro.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}})).unwrap();
        assert_eq!(init["result"]["protocolVersion"], json!("2025-03-26"));
        assert!(ro
            .handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            .is_none());
        let tools = ro
            .handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}))
            .unwrap();
        assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 5);
        let denied_build = ro.handle(&json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "write_script", "arguments": {"path": "a.rhai", "content": "x"}}})).unwrap();
        assert_eq!(denied_build["result"]["isError"], json!(true));
        let denied = ro.handle(&json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "init_run", "arguments": {"run": "r", "plan": "p.json"}}})).unwrap();
        assert_eq!(denied["result"]["isError"], json!(true));
        assert!(ro.scoped("../x").is_err());
        assert!(ro
            .scoped(if cfg!(windows) { "C:\\x" } else { "/x" })
            .is_err());
        assert!(ro.scoped("a/b.json").is_ok());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn full_run_over_stdio() {
        let d = ws();
        std::fs::write(
            d.join("plan.json"),
            r#"{"schema": 1, "parts": [{"id": "base"}]}"#,
        )
        .unwrap();
        std::fs::write(d.join("m.geo"), "box base 1 1 1 #cccccc 0 0.5 0").unwrap();
        let srv = Server::new(&d, true).unwrap();
        let msgs = [
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "init_run", "arguments": {"run": "run", "plan": "plan.json"}}}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "build_candidate", "arguments": {"run": "run", "model": "m.geo"}}}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "decide_candidate", "arguments": {"run": "run", "accept": true, "evidence": "looks right"}}}),
            json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "finish_run", "arguments": {"run": "run"}}}),
        ];
        let input: String = msgs.iter().map(|m| format!("{m}\n")).collect();
        let mut out = Vec::new();
        srv.serve(input.as_bytes(), &mut out).unwrap();
        let replies: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(replies.len(), 4);
        for r in &replies {
            assert_eq!(r["result"]["isError"], json!(false), "{r}");
        }
        assert_eq!(
            replies[3]["result"]["structuredContent"]["finished"],
            json!(true)
        );
        let revision = replies[1]["result"]["structuredContent"]["id"]
            .as_str()
            .unwrap();
        assert!(d
            .join("run")
            .join(revision)
            .join("source.geo.txt")
            .is_file());
        let _ = std::fs::remove_dir_all(d);
    }

    fn call(srv: &Server, id: u64, name: &str, args: Value) -> Value {
        srv.handle(&json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}}))
            .unwrap()["result"]
            .clone()
    }

    #[test]
    fn scripts_build_and_export_every_kind() {
        let d = ws();
        let srv = Server::new(&d, true).unwrap();
        let api = call(&srv, 1, "api_reference", json!({"topic": "functions"}));
        let text = api["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("particles(") && text.contains("rig("), "{text}");
        assert_eq!(call(&srv, 2, "api_reference", json!({"topic": "x"}))["isError"], json!(true));

        let scripts = [
            ("art/caixa.rhai", "const LADO = 1.0;\nfn build() { box(global::LADO, 1, 1).named(\"caixa\") }", "model"),
            ("art/ponto.rhai", "fn build() { let s = sprite(8, 8); s.rect(2, 2, 4, 4, 0xff0000); #{ a: anim([s, s], #{ fps: 4 }) } }", "sprites"),
            ("art/brilho.rhai", "fn build() { particles(#{ amount: 6, lifetime: 0.5 }) }", "particles"),
            ("art/braco.rhai", "fn build() { let sk = skeleton(); sk.bone(\"a\", \"\", [0, 0, 0]); sk.bone(\"b\", \"a\", [0, 0.5, 0]); let c = clip(\"x\", 1.0); c.rot(\"b\", [[0, 0, 0, 0], [0.5, 0, 0, 40]]); rig(box(0.1, 1, 0.1).move(0, 0.5, 0), sk, [c]) }", "animated model"),
        ];
        for (i, (path, src, kind)) in scripts.iter().enumerate() {
            let w = call(&srv, 10 + i as u64, "write_script", json!({"path": path, "content": src}));
            assert_eq!(w["isError"], json!(false), "{w}");
            let b = call(&srv, 20 + i as u64, "build", json!({"path": path}));
            assert_eq!(b["isError"], json!(false), "{b}");
            assert_eq!(b["structuredContent"]["kind"], json!(kind));
            assert_eq!(b["content"][1]["type"], json!("image"), "{path}");
            assert_eq!(b["content"][1]["mimeType"], json!("image/png"));
            let e = call(&srv, 30 + i as u64, "export", json!({"path": path}));
            assert_eq!(e["isError"], json!(false), "{e}");
            assert!(!e["structuredContent"]["files"].as_array().unwrap().is_empty());
        }
        assert!(d.join("art/out/caixa.glb").is_file());
        assert!(d.join("art/out/brilho.tscn").is_file());
        assert!(d.join("art/out/ponto.tres").is_file());
        assert!(d.join("art/out/braco_anim.png").is_file());
        let big = call(&srv, 40, "build", json!({"path": "art/caixa.rhai", "params": {"LADO": 3.0}}));
        assert!(big["structuredContent"]["summary"].as_str().unwrap().contains("\"width\":3"), "{big}");
        let list = call(&srv, 41, "list_scripts", json!({}));
        assert_eq!(list["structuredContent"]["scripts"].as_array().unwrap().len(), 4);
        let read = call(&srv, 42, "read_script", json!({"path": "art/brilho.rhai"}));
        assert!(read["structuredContent"]["content"].as_str().unwrap().contains("particles"));
        assert_eq!(call(&srv, 43, "write_script", json!({"path": "x.txt", "content": "a"}))["isError"], json!(true));
        assert_eq!(call(&srv, 44, "build", json!({"path": "../fora.rhai"}))["isError"], json!(true));
        let _ = std::fs::remove_dir_all(d);
    }
}
