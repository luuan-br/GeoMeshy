//! Assistente: pede ao Claude para escrever ou ajustar o script aberto. O Claude usa uma
//! ferramenta, `escrever_script`; o app roda o script e devolve o que saiu (medidas ou erro e
//! uma imagem do resultado), para ele conferir e corrigir. Cada versão vai para o editor na
//! hora (evento `ia-evento`), e o usuário pode desfazer com Ctrl+Z.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use anthropic::types::beta::messages::{
    BetaCacheControlEphemeral, BetaContentBlock, BetaFallbacksParam, BetaImageBlockParam,
    BetaMessageParam, BetaOutputConfig, BetaStopReason, BetaTextBlockParam, BetaTool,
    BetaToolResultBlockParam, BetaToolResultBlockParamContent, BetaToolUseBlock, MessageCreateParams,
};
use anthropic::Client;
use geomeshy_lang::Output;
use geomeshy_sprite::Canvas;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};

const SERVICO: &str = "geomeshy-studio";
const CONTA: &str = "anthropic-api-key";
const RODADAS: usize = 8;
const SEM_CREDENCIAL: &str = "Sem credenciais da API do Claude. Clique em Configurar no painel do Assistente e \
cole uma chave de API (console.anthropic.com), ou faça `ant auth login` num terminal e reabra o app.";

/// Conversas por arquivo (o histórico completo, como a API devolveu) e o pedido de parar.
#[derive(Default)]
pub struct Ia {
    conversas: Mutex<HashMap<String, Vec<BetaMessageParam>>>,
    parar: AtomicBool,
    ocupado: AtomicBool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    pub modelo: String,
    pub esforco: String,
}

impl Default for Config {
    fn default() -> Self {
        Config { modelo: "claude-opus-5-5".into(), esforco: "high".into() }
    }
}

fn arquivo_config(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("assistente.json"))
}

fn ler_config(app: &AppHandle) -> Config {
    arquivo_config(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn chave_salva() -> Option<String> {
    keyring::Entry::new(SERVICO, CONTA).ok()?.get_password().ok().filter(|k| !k.trim().is_empty())
}

/// Há credencial fora do app? (variáveis do SDK ou um perfil salvo pelo `ant auth login`).
/// `Client::from_env()` não falha sem credencial; ela só falta na hora da requisição.
fn credencial_ambiente() -> bool {
    let tem = |v: &str| std::env::var(v).is_ok_and(|x| !x.trim().is_empty());
    if ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_PROFILE", "ANTHROPIC_FEDERATION_RULE_ID"]
        .iter()
        .any(|v| tem(v))
    {
        return true;
    }
    anthropic::credentials::profiles::ConfigDir::from_env()
        .and_then(|d| d.active_profile().and_then(|n| d.load(&n)))
        .is_ok()
}

/// Cliente com a chave salva no app (Gerenciador de Credenciais do Windows) ou, sem ela,
/// as credenciais do ambiente (`ANTHROPIC_API_KEY` ou o login do `ant auth login`).
fn cliente() -> Result<Client, String> {
    match chave_salva() {
        Some(k) => Client::new(k).map_err(|e| e.to_string()),
        None if !credencial_ambiente() => Err(SEM_CREDENCIAL.to_string()),
        None => Client::from_env().map_err(|_| {
            "Sem credenciais da API do Claude. Abra o ⚙ do Assistente e cole uma chave de API \
             (console.anthropic.com), ou faça `ant auth login` / defina ANTHROPIC_API_KEY e reabra o app."
                .to_string()
        }),
    }
}

#[tauri::command]
pub fn ia_config(app: AppHandle) -> Value {
    let c = ler_config(&app);
    let fonte = if chave_salva().is_some() {
        "app"
    } else if credencial_ambiente() {
        "ambiente"
    } else {
        "nenhuma"
    };
    json!({ "modelo": c.modelo, "esforco": c.esforco, "credencial": fonte })
}

#[tauri::command]
pub fn ia_salvar_config(app: AppHandle, modelo: String, esforco: String) -> Result<(), String> {
    let p = arquivo_config(&app).ok_or("pasta de configuração indisponível")?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let c = Config { modelo, esforco };
    std::fs::write(p, serde_json::to_string_pretty(&c).unwrap_or_default()).map_err(|e| e.to_string())
}

/// Guarda a chave no Gerenciador de Credenciais do Windows (vazia = apagar).
#[tauri::command]
pub fn ia_salvar_chave(chave: String) -> Result<(), String> {
    let e = keyring::Entry::new(SERVICO, CONTA).map_err(|e| e.to_string())?;
    if chave.trim().is_empty() {
        let _ = e.delete_credential();
        return Ok(());
    }
    e.set_password(chave.trim()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn ia_limpar(path: String, ia: State<'_, Ia>) {
    ia.conversas.lock().unwrap().remove(&path);
}

#[tauri::command]
pub fn ia_parar(ia: State<'_, Ia>) {
    ia.parar.store(true, Ordering::SeqCst);
}

// ---------- prompt ----------

fn sistema() -> &'static str {
    static S: OnceLock<String> = OnceLock::new();
    S.get_or_init(|| {
        format!(
            "You are the assistant inside GeoMeshy Studio, a desktop app where the user makes game art as \
code with GeoMeshy: 3D models (Rhai scripts or the compact .geo language), pixel-art sprites and \
animations, particle effects and skeletal animation, all exported to Godot 4. The user is making an HD-2D game in Godot.\n\n\
Each message carries the script open in the editor and the user's request. To change the script, call \
`escrever_script` with the complete new file. The app runs it and returns what it produced: \
measurements or the error, and an image of the result (views of a model, the zoomed sprites, or the \
particle flipbook). Look at the image and fix what is wrong before you finish; one or two rounds are \
usually enough. If the request is only a question, answer it without writing.\n\n\
Keep the file's structure and its top-level numeric constants: the app shows them as sliders. Add a \
constant for a value the user will likely tune. Write comments in Brazilian Portuguese and reply in the \
user's language. Keep the kind of asset the file builds unless the user asks for another. Finish with a \
short summary of what changed and anything you could not do.\n\n\
# GeoMeshy guide\n\n{}\n\n# Method\n\n{}\n\n# The .geo language\n\n{}\n\n# Pixel sprites\n\n{}\n\n\
# Particle effects\n\n{}\n\n# Skeletal animation\n\n{}\n\n# Every script function (generated from the engine)\n\n```\n{}\n```\n",
            include_str!("../../../../SKILL.md"),
            include_str!("../../../../METHOD.md"),
            include_str!("../../../../docs/geo-language.md"),
            include_str!("../../../../docs/sprites.md"),
            include_str!("../../../../docs/particles.md"),
            include_str!("../../../../docs/animation.md"),
            geomeshy_lang::api_signatures().join("\n"),
        )
    })
}

/// Entrada da ferramenta.
#[derive(Deserialize, schemars::JsonSchema)]
struct EscreverScript {
    /// The complete new content of the script file, not a diff.
    script: String,
    /// One short sentence in Brazilian Portuguese saying what this version changes.
    resumo: String,
}

fn ferramenta() -> BetaTool {
    BetaTool::strict_for_type::<EscreverScript>("escrever_script")
        .description(
            "Replace the script open in the editor with a new complete version. The app builds it and \
returns the measurements or the error, plus an image of the result.",
        )
        .eager_input_streaming(true)
}

// ---------- retorno da ferramenta ----------

/// Imagem do resultado para o Claude conferir (PNG).
fn imagem(out: &Output) -> Option<Vec<u8>> {
    match out {
        Output::Model(m) if m.rig.as_ref().is_some_and(|r| !r.clips.is_empty()) => {
            let style = m.meta.style.as_deref().and_then(geomeshy_render::Style::parse).unwrap_or(geomeshy_render::Style::Studio);
            geomeshy_workflow::anim_sheet(m, style, 5).map(|i| i.encode_png())
        }
        Output::Model(m) => {
            let style = m
                .meta
                .style
                .as_deref()
                .and_then(geomeshy_render::Style::parse)
                .unwrap_or(geomeshy_render::Style::Studio);
            let o = geomeshy_render::SheetOptions {
                views: ["front", "side", "three_quarter"].map(String::from).to_vec(),
                size: 380,
                title: m.meta.title.clone().unwrap_or_default(),
                style,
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
            let s = fx.bake();
            let z = (160 / fx.bake.size[1].max(1)).clamp(1, 6);
            let mut s = s.on_background(0x232833).zoom(z);
            if s.w > 1800 {
                s = s.crop(0, 0, 1800, s.h);
            }
            Some(s.encode_png())
        }
    }
}

fn resumo(out: &Output, secs: f64) -> String {
    match out {
        Output::Model(m) => {
            let rep = geomeshy_validation::check::report(&m.mesh, m.meta.expect.as_ref())
                .map(|r| r.to_string())
                .unwrap_or_default();
            let anim = m.rig.as_ref().map_or(String::new(), |r| {
                let clips: Vec<String> = r.clips.iter().map(|c| format!("{} ({}s{})", c.name, c.length, if c.looped { ", loop" } else { "" })).collect();
                format!(" Rig: {} bones, clips: {}. The image shows each clip as a row of poses at the three-quarter view.", r.skeleton.bones.len(), clips.join(", "))
            });
            format!("Built a model in {secs:.2}s. Report: {rep}.{anim}")
        }
        Output::Sprites(list) => {
            let itens: Vec<String> = list
                .iter()
                .map(|it| {
                    let c = &it.canvas;
                    let a = it.anim.as_ref().map_or(String::new(), |a| {
                        format!(", {} rows x {} frames of {}x{} at {} fps", a.row_count(c), a.columns(c), a.frame[0], a.frame[1], a.fps)
                    });
                    format!("{} {}x{} px, {} colors{a}", if it.name.is_empty() { "sprite" } else { &it.name }, c.w, c.h, c.colors().len())
                })
                .collect();
            format!("Built {} sprite(s) in {secs:.2}s: {}. The image shows them zoomed on green.", list.len(), itens.join("; "))
        }
        Output::Effect(fx) => format!(
            "Built a particle effect in {secs:.2}s: {} emitter(s), {:.2}s {}, flipbook {} frames of {}x{} px (shown zoomed on dark).",
            fx.emitters.len(),
            fx.duration(),
            if fx.one_shot() { "one shot" } else { "loop" },
            fx.bake.frames,
            fx.bake.size[0],
            fx.bake.size[1]
        ),
    }
}

fn evento(app: &AppHandle, v: Value) {
    let _ = app.emit("ia-evento", v);
}

/// Roda uma chamada da ferramenta e monta o resultado.
fn executar(app: &AppHandle, path: &str, call: &BetaToolUseBlock) -> BetaToolResultBlockParam {
    let entrada = match call.parse_input::<EscreverScript>() {
        Ok(e) if !e.script.trim().is_empty() => e,
        Ok(_) => return call.error_result("INVALID_INPUT: the script is empty"),
        Err(e) => return call.error_result(format!("INVALID_JSON: {e}. Send the call again.")),
    };
    evento(app, json!({ "tipo": "script", "script": entrada.script, "resumo": entrada.resumo }));
    evento(app, json!({ "tipo": "status", "texto": "Gerando o resultado…" }));
    match crate::rodar(path, &entrada.script, &[]) {
        Err(e) => call.error_result(format!("The script failed: {e}")),
        Ok((out, secs)) => {
            let mut c = BetaToolResultBlockParamContent::from(resumo(&out, secs));
            if let Some(png) = imagem(&out) {
                c.push(BetaImageBlockParam::from_bytes(png, anthropic::types::beta::messages::BetaBase64ImageSourceMediaType::Png));
            }
            call.result(c)
        }
    }
}

/// Uma rodada do pedido: conversa com o Claude até ele terminar (ou o limite de rodadas).
#[tauri::command]
pub async fn ia_pedir(
    app: AppHandle,
    ia: State<'_, Ia>,
    path: String,
    nome: String,
    src: String,
    pedido: String,
) -> Result<Value, String> {
    if ia.ocupado.swap(true, Ordering::SeqCst) {
        return Err("O assistente já está trabalhando num pedido.".into());
    }
    ia.parar.store(false, Ordering::SeqCst);
    let r = conversar(&app, &ia, &path, &nome, &src, &pedido).await;
    ia.ocupado.store(false, Ordering::SeqCst);
    r
}

async fn conversar(app: &AppHandle, ia: &Ia, path: &str, nome: &str, src: &str, pedido: &str) -> Result<Value, String> {
    let client = cliente()?;
    let cfg = ler_config(app);
    let mut historico = ia.conversas.lock().unwrap().get(path).cloned().unwrap_or_default();
    historico.push(BetaMessageParam::user(format!(
        "File: {nome}\nScript currently in the editor:\n```\n{src}\n```\n\nRequest: {pedido}"
    )));
    let esforco = match cfg.esforco.as_str() {
        "low" => anthropic::types::beta::messages::BetaEffortLevel::Low,
        "medium" => anthropic::types::beta::messages::BetaEffortLevel::Medium,
        "xhigh" => anthropic::types::beta::messages::BetaEffortLevel::XHigh,
        _ => anthropic::types::beta::messages::BetaEffortLevel::High,
    };
    let mut texto_final = String::new();
    let (mut ent, mut sai, mut cache) = (0u64, 0u64, 0u64);
    let mut scripts = 0;
    for rodada in 0..RODADAS {
        if ia.parar.load(Ordering::SeqCst) {
            texto_final.push_str("\n(parado a pedido)");
            break;
        }
        evento(app, json!({ "tipo": "status", "texto": if rodada == 0 { "Pensando…" } else { "Conferindo o resultado…" } }));
        let mut params = MessageCreateParams::new(cfg.modelo.as_str(), historico.clone(), 64000)
            .system([BetaTextBlockParam::new(sistema()).cache_control(BetaCacheControlEphemeral::new())])
            .add_tool(ferramenta())
            .output_config(BetaOutputConfig::new().effort(esforco.clone()));
        // Se o modelo recusar por engano, o servidor tenta outro modelo (o Haiku não tem isso).
        if !cfg.modelo.contains("haiku") {
            params = params.add_beta("server-side-fallback-2026-07-01").fallbacks(BetaFallbacksParam::Default);
        }
        let mut stream = client
            .beta()
            .messages()
            .create_stream(&params)
            .accumulate()
            .await
            .map_err(|e| format!("Erro da API: {e}"))?;
        while let Some(ev) = stream.try_next().await.map_err(|e| format!("Erro no streaming: {e}"))? {
            if let Some(t) = ev.text_delta() {
                evento(app, json!({ "tipo": "texto", "delta": t }));
            }
            if ia.parar.load(Ordering::SeqCst) {
                break;
            }
        }
        let mut reply = stream.final_message().await.map_err(|e| format!("Erro no streaming: {e}"))?;
        ent += reply.usage.input_tokens as u64;
        sai += reply.usage.output_tokens as u64;
        cache += reply.usage.cache_read_input_tokens.unwrap_or(0) as u64;
        // Depois de um bloco `fallback`, o que veio antes é do modelo que recusou: descarta.
        if let Some(i) = reply.content.iter().position(|b| b.kind() == "fallback") {
            let mut k = 0;
            reply.content.retain(|b| {
                let keep = k >= i || !matches!(b, BetaContentBlock::ToolUse(_) | BetaContentBlock::Thinking(_));
                k += 1;
                keep
            });
        }
        reply.content.retain(|b| !matches!(b, BetaContentBlock::Text(t) if t.text.is_empty()));
        let texto = reply.text();
        if !texto.is_empty() {
            texto_final = texto;
        }
        match reply.stop_reason {
            Some(BetaStopReason::ToolUse) => {
                let calls: Vec<BetaToolUseBlock> = reply.tool_uses().cloned().collect();
                historico.push(reply.into());
                let base_path = path.to_string();
                let app2 = app.clone();
                let resultados = tauri::async_runtime::spawn_blocking(move || {
                    calls.iter().map(|c| executar(&app2, &base_path, c)).collect::<Vec<_>>()
                })
                .await
                .map_err(|e| e.to_string())?;
                scripts += resultados.len();
                historico.push(BetaMessageParam::user(resultados));
                evento(app, json!({ "tipo": "texto", "delta": "\n" }));
            }
            Some(BetaStopReason::PauseTurn) => historico.push(reply.into()),
            Some(BetaStopReason::EndTurn) | None => {
                historico.push(reply.into());
                break;
            }
            Some(BetaStopReason::MaxTokens) => {
                texto_final.push_str("\n(a resposta foi cortada por tamanho)");
                break;
            }
            Some(BetaStopReason::Refusal) => {
                texto_final = "O modelo recusou este pedido.".into();
                break;
            }
            Some(_) => break,
        }
        if rodada == RODADAS - 1 {
            texto_final.push_str("\n(limite de rodadas atingido)");
        }
    }
    // Só guarda um histórico que termina numa resposta do assistente.
    if matches!(historico.last(), Some(m) if matches!(m, BetaMessageParam::Assistant(_))) {
        ia.conversas.lock().unwrap().insert(path.to_string(), historico);
    }
    Ok(json!({ "texto": texto_final, "scripts": scripts, "uso": { "entrada": ent, "saida": sai, "cache": cache } }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_tem_guias_e_api() {
        let s = sistema();
        for t in ["escrever_script", "# Pixel sprites", "# Particle effects", "# Skeletal animation", "mirror_x(", "anim(array, map)", "particles(", "sphere("] {
            assert!(s.contains(t), "falta {t}");
        }
        assert!(s.len() < 60_000, "prompt grande demais: {}", s.len());
    }

    #[test]
    fn ferramenta_estrita_com_streaming() {
        let v = serde_json::to_value(ferramenta()).unwrap();
        assert_eq!(v["name"], "escrever_script");
        assert_eq!(v["strict"], true);
        assert_eq!(v["eager_input_streaming"], true);
        assert_eq!(v["input_schema"]["additionalProperties"], false);
        let req = v["input_schema"]["required"].as_array().unwrap();
        assert!(req.iter().any(|x| x == "script") && req.iter().any(|x| x == "resumo"));
    }

    fn rodar(src: &str) -> (Output, f64) {
        (geomeshy_lang::run_any(src, None, false, None).unwrap(), 0.01)
    }

    #[test]
    fn imagens_de_retorno() {
        let png = |b: &[u8]| b.starts_with(&[0x89, b'P', b'N', b'G']);
        for src in [
            "fn build() { box(1, 1, 1) }",
            "fn build() { let s = sprite(16, 16); s.rect(2, 2, 8, 8, 0xff0000); #{ a: anim([s, s], #{ fps: 4 }) } }",
            "fn build() { particles(#{ amount: 10, lifetime: 0.5 }) }",
        ] {
            let (out, secs) = rodar(src);
            let img = imagem(&out).expect("sem imagem");
            assert!(png(&img), "{src}");
            assert!(!resumo(&out, secs).is_empty());
        }
    }
}
