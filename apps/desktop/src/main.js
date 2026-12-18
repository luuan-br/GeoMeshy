// GeoMeshy Studio: lista de scripts, editor, geração ao vivo e exportação.
import "./style.css";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { EditorView, basicSetup } from "codemirror";
import { keymap } from "@codemirror/view";
import { StateEffect, StateField } from "@codemirror/state";
import { Decoration } from "@codemirror/view";
import { rust } from "@codemirror/lang-rust";
import { oneDark } from "@codemirror/theme-one-dark";
import { criarViewer } from "./viewer3d.js";
import { criarSprites } from "./sprites.js";
import { criarAssistente } from "./assistente.js";
import modeloTpl from "./modelos/modelo.rhai?raw";
import spriteTpl from "./modelos/sprite.rhai?raw";
import fxTpl from "./modelos/fx.rhai?raw";

const $ = (id) => document.getElementById(id);
const st = {
  dir: localStorage.getItem("pasta") || "",
  arquivos: [],
  path: "",
  salvo: "",       // texto em disco (com \n)
  crlf: false,     // o arquivo usa \r\n: mantém ao salvar
  mtime: 0,
  params: [],      // do script
  valores: {},     // sliders mexidos: nome -> valor
  gerando: false,
  pendente: false,
  ultimo: null,    // tipo do último resultado
  arquivoDoUltimo: "",
};

// ---------- editor ----------
const marcarErro = StateEffect.define();
const linhaErro = StateField.define({
  create: () => Decoration.none,
  update(deco, tr) {
    deco = deco.map(tr.changes);
    for (const e of tr.effects) {
      if (!e.is(marcarErro)) continue;
      deco = Decoration.none;
      if (e.value && e.value <= tr.state.doc.lines) {
        const l = tr.state.doc.line(e.value);
        deco = Decoration.set([Decoration.line({ class: "cm-linha-erro" }).range(l.from)]);
      }
    }
    return deco;
  },
  provide: (f) => EditorView.decorations.from(f),
});

let timerEdicao = null;
const editor = new EditorView({
  parent: $("editor"),
  extensions: [
    basicSetup,
    rust(),
    oneDark,
    linhaErro,
    EditorView.theme({ "&": { backgroundColor: "#232833" }, ".cm-gutters": { backgroundColor: "#232833" } }),
    keymap.of([
      { key: "Mod-s", run: () => { salvar(); return true; } },
      { key: "Mod-Enter", run: () => { gerar(); return true; } },
    ]),
    EditorView.updateListener.of((u) => {
      if (!u.docChanged || carregando) return;
      atualizarTitulo();
      clearTimeout(timerEdicao);
      timerEdicao = setTimeout(async () => { await lerParams(); gerar(); }, 650);
    }),
  ],
});
let carregando = false;
const texto = () => editor.state.doc.toString();
function porTexto(t) {
  carregando = true;
  editor.dispatch({ changes: { from: 0, to: editor.state.doc.length, insert: t } });
  carregando = false;
}
function irParaLinha(n) {
  const l = editor.state.doc.line(Math.min(n, editor.state.doc.lines));
  editor.dispatch({ selection: { anchor: l.from }, scrollIntoView: true });
  editor.focus();
}

// ---------- visualizadores ----------
const v3 = criarViewer($("v3d"));
let paletaAtual = [];
const v2 = criarSprites($("v2d"), (lista) => { paletaAtual = lista; desenharPaleta(); });

function desenharPaleta() {
  const box = $("paleta");
  if (!box) return;
  box.innerHTML = "";
  for (const c of paletaAtual.slice(0, 64)) {
    const b = document.createElement("button");
    b.style.background = "#" + c.hex;
    b.title = `0x${c.hex} · ${c.n} px (clique para copiar)`;
    b.setAttribute("aria-label", `Copiar a cor 0x${c.hex}`);
    b.onclick = async () => {
      try { await navigator.clipboard.writeText("0x" + c.hex); estado(`Copiado 0x${c.hex}`, "ok"); }
      catch { estado(`0x${c.hex}`, ""); }
    };
    box.appendChild(b);
  }
}
$("t-enquadrar").onclick = () => v3.enquadrar();
$("t-arame").onchange = (e) => v3.aramado(e.target.checked);
$("t-grade").onchange = (e) => v3.grade(e.target.checked);
$("t-pausar").onchange = (e) => v3.pausar(e.target.checked);
$("t-clip").onchange = (e) => v3.tocarClipe(e.target.value);
$("t-ossos").onchange = (e) => v3.ossos(e.target.checked);
let temAnimacao = false;
$("t-vel").onchange = (e) => v3.velocidade(Number(e.target.value));

// efeitos: alterna entre a prévia 3D e o flipbook baked
let vistaFx = "3d";
function escolherVistaFx(v) {
  vistaFx = v;
  $("fx-3d").setAttribute("aria-selected", String(v === "3d"));
  $("fx-flip").setAttribute("aria-selected", String(v === "flip"));
  modoPalco(st.ultimo);
}
$("fx-3d").onclick = () => escolherVistaFx("3d");
$("fx-flip").onclick = () => escolherVistaFx("flip");

function modoPalco(tipo) {
  const e3d = tipo === "model" || (tipo === "fx" && vistaFx === "3d");
  const e2d = tipo === "sprites" || (tipo === "fx" && vistaFx === "flip");
  $("palco-vazio").hidden = !!tipo;
  $("v3d").style.visibility = e3d ? "visible" : "hidden";
  $("v2d").hidden = !e2d;
  $("ferr3d").hidden = !e3d;
  $("fx-modo").hidden = tipo !== "fx";
  for (const el of document.querySelectorAll(".so-fx")) el.hidden = tipo !== "fx";
  for (const el of document.querySelectorAll(".so-anim")) el.hidden = !(tipo === "model" && temAnimacao);
  for (const el of document.querySelectorAll(".so-tempo")) el.hidden = !(tipo === "fx" || (tipo === "model" && temAnimacao));
  $("t-arame").parentElement.hidden = tipo === "fx";
}

function imagem(bytes) {
  return new Promise((ok, falha) => {
    const img = new Image();
    img.onload = () => ok(img);
    img.onerror = falha;
    img.src = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
  });
}
modoPalco(null);

// ---------- assistente ----------
const assistente = criarAssistente({
  contexto: () => ({
    path: st.path,
    nome: st.arquivos.find((a) => a.path === st.path)?.rel || st.path.split(/[\\/]/).pop() || "",
    src: texto(),
  }),
  // nova versão escrita pelo assistente: entra no editor como uma edição (Ctrl+Z desfaz)
  aplicarScript: async (script) => {
    editor.dispatch({ changes: { from: 0, to: editor.state.doc.length, insert: script } });
    clearTimeout(timerEdicao);
    atualizarTitulo();
    await lerParams();
    gerar();
  },
});

// ---------- arquivos ----------
async function escolherPasta() {
  const d = await open({ directory: true, defaultPath: st.dir || undefined, title: "Pasta do projeto" });
  if (!d) return;
  st.dir = d;
  localStorage.setItem("pasta", d);
  await listar();
}
$("pasta").onclick = escolherPasta;

async function listar() {
  $("pasta").textContent = st.dir ? st.dir.split(/[\\/]/).pop() : "Abrir pasta…";
  $("pasta").title = st.dir || "Escolher a pasta do projeto";
  $("btn-novo").disabled = !st.dir;
  if (!st.dir) return;
  try {
    st.arquivos = await invoke("list_dir", { dir: st.dir });
  } catch (e) {
    mensagem(String(e), "erro");
    st.arquivos = [];
  }
  desenharLista();
}

function desenharLista() {
  const ul = $("lista");
  ul.innerHTML = "";
  $("lista-vazia").hidden = st.arquivos.length > 0;
  let grupo = null;
  for (const a of st.arquivos) {
    const partes = a.rel.split("/");
    const nome = partes.pop();
    const g = partes.join("/");
    if (g !== grupo) {
      grupo = g;
      if (g) {
        const li = document.createElement("li");
        li.className = "grupo";
        li.textContent = g;
        ul.appendChild(li);
      }
    }
    const li = document.createElement("li");
    const b = document.createElement("button");
    const ponto = nome.lastIndexOf(".");
    b.innerHTML = `${esc(nome.slice(0, ponto))}<span class="ext">${esc(nome.slice(ponto))}</span>`;
    b.title = a.rel;
    b.className = a.path === st.path ? "atual" : "";
    b.onclick = () => abrir(a.path);
    li.appendChild(b);
    ul.appendChild(li);
  }
}

async function abrir(path) {
  if (st.path && texto() !== st.salvo && !confirm("O script atual tem mudanças não salvas. Descartar?")) return;
  try {
    const bruto = await invoke("read_text", { path });
    const t = bruto.replace(/\r\n/g, "\n");
    st.path = path;
    st.crlf = bruto.includes("\r\n");
    st.salvo = t;
    st.mtime = await invoke("mtime", { path });
    st.valores = {};
    porTexto(t);
    localStorage.setItem("arquivo:" + st.dir, path);
    assistente.arquivo(path);
    desenharLista();
    atualizarTitulo();
    await lerParams();
    gerar(true);
  } catch (e) {
    mensagem(String(e), "erro");
  }
}

function atualizarTitulo() {
  const rel = st.arquivos.find((a) => a.path === st.path)?.rel || st.path.split(/[\\/]/).pop() || "";
  const sujo = st.path && texto() !== st.salvo;
  $("atual").innerHTML = rel ? `<b>${esc(rel)}</b>${sujo ? " · não salvo" : ""}` : "";
}

async function salvar() {
  if (!st.path) return;
  const t = texto();
  await invoke("write_text", { path: st.path, text: st.crlf ? t.replace(/\n/g, "\r\n") : t });
  st.salvo = t;
  st.mtime = await invoke("mtime", { path: st.path });
  atualizarTitulo();
  gerar();
}

// recarrega se outro programa (por exemplo o Claude Code) mudar o arquivo aberto
setInterval(async () => {
  if (!st.path || st.gerando) return;
  const m = await invoke("mtime", { path: st.path });
  if (!m || m === st.mtime) return;
  st.mtime = m;
  const t = (await invoke("read_text", { path: st.path })).replace(/\r\n/g, "\n");
  if (t === st.salvo) return;
  if (texto() !== st.salvo) {
    mensagem("O arquivo mudou no disco, mas há edições não salvas aqui. Salve para sobrescrever ou reabra o arquivo para pegar a versão do disco.", "erro");
    return;
  }
  st.salvo = t;
  porTexto(t);
  await lerParams();
  gerar();
}, 1200);

// ---------- MCP ----------
$("btn-mcp").onclick = async () => {
  if (!st.dir) return mensagem("Abra uma pasta primeiro: ela será a área de trabalho do MCP.", "erro");
  const c = await invoke("mcp_comando", { dir: st.dir });
  $("mcp-cc").textContent = c.claude_code;
  $("mcp-cd").textContent = c.claude_desktop;
  $("mcp").showModal();
};
for (const b of document.querySelectorAll("[data-copiar]")) {
  b.onclick = async () => {
    try { await navigator.clipboard.writeText($(b.dataset.copiar).textContent); b.textContent = "Copiado"; }
    catch { b.textContent = "Selecione e copie"; }
    setTimeout(() => (b.textContent = "Copiar"), 1500);
  };
}

// ---------- novo script ----------
$("btn-novo").onclick = () => { $("novo").hidden = false; $("novo-nome").focus(); };
$("novo-cancelar").onclick = () => { $("novo").hidden = true; };
$("novo").onsubmit = async (ev) => {
  ev.preventDefault();
  let nome = $("novo-nome").value.trim().replace(/\\/g, "/");
  if (!nome) return;
  if (!/\.(rhai|geo)$/.test(nome)) nome += ".rhai";
  if (nome.includes("..")) return mensagem("Use um caminho dentro da pasta do projeto.", "erro");
  const path = st.dir.replace(/[\\/]$/, "") + "/" + nome;
  if (st.arquivos.some((a) => a.path.replace(/\\/g, "/") === path.replace(/\\/g, "/"))) {
    return mensagem(`Já existe ${nome}.`, "erro");
  }
  const tpl = { sprite: spriteTpl, fx: fxTpl }[$("novo-tipo").value] || modeloTpl;
  await invoke("write_text", { path, text: tpl });
  $("novo").hidden = true;
  $("novo-nome").value = "";
  await listar();
  const a = st.arquivos.find((x) => x.path.replace(/\\/g, "/").endsWith(nome));
  abrir(a ? a.path : path);
};

// ---------- parâmetros ----------
async function lerParams() {
  st.params = await invoke("params", { src: texto() });
  for (const k of Object.keys(st.valores)) {
    const p = st.params.find((x) => x.name === k);
    if (!p || p.value === st.valores[k]) delete st.valores[k];
  }
  desenharParams();
}

function faixa(p) {
  const v = p.value, a = Math.abs(v);
  if (p.int) {
    const hi = Math.max(v * 2, v + 10, 1);
    return { min: Math.min(0, v * 2), max: hi, step: 1 };
  }
  const r = a > 0 ? a * 2 : 1;
  return { min: v >= 0 ? Math.max(0, v - r) : v - r, max: v + r, step: r / 200 };
}

function desenharParams() {
  const box = $("params");
  const mexido = Object.keys(st.valores).length > 0;
  $("btn-gravar").disabled = !mexido;
  $("btn-reset").disabled = !mexido;
  if (!st.params.length) {
    box.innerHTML = `<p class="dica">Constantes numéricas do topo do script (<code>const RAIO = 2.5;</code>) viram sliders aqui.</p>`;
    return;
  }
  box.innerHTML = "";
  for (const p of st.params) {
    const atual = st.valores[p.name] ?? p.value;
    const f = faixa(p);
    const row = document.createElement("div");
    row.className = "param" + (p.name in st.valores ? " mudou" : "");
    row.innerHTML = `<span title="linha ${p.line}">${esc(p.name)}</span>`;
    const r = document.createElement("input");
    Object.assign(r, { type: "range", min: Math.min(f.min, atual), max: Math.max(f.max, atual), step: f.step, value: atual });
    r.setAttribute("aria-label", p.name);
    const n = document.createElement("input");
    Object.assign(n, { type: "number", step: p.int ? 1 : "any", value: fmt(atual, p.int) });
    n.setAttribute("aria-label", p.name + " (valor)");
    const mudar = (val) => {
      let x = Number(val);
      if (!Number.isFinite(x)) return;
      if (p.int) x = Math.round(x);
      if (x === p.value) delete st.valores[p.name]; else st.valores[p.name] = x;
      row.classList.toggle("mudou", p.name in st.valores);
      const m = Object.keys(st.valores).length > 0;
      $("btn-gravar").disabled = !m;
      $("btn-reset").disabled = !m;
      gerarLogo();
    };
    r.oninput = () => { n.value = fmt(Number(r.value), p.int); mudar(r.value); };
    n.onchange = () => { r.value = n.value; mudar(n.value); };
    row.querySelector("span").ondblclick = () => irParaLinha(p.line);
    row.append(r, n);
    box.appendChild(row);
  }
}
let timerParam = null;
function gerarLogo() { clearTimeout(timerParam); timerParam = setTimeout(() => gerar(), 120); }

$("btn-reset").onclick = () => { st.valores = {}; desenharParams(); gerar(); };
$("btn-gravar").onclick = async () => {
  const novo = await invoke("apply_params", { src: texto(), values: Object.entries(st.valores) });
  st.valores = {};
  porTexto(novo);
  await salvar();
  await lerParams();
};

// ---------- gerar ----------
async function gerar(novoArquivo = false) {
  if (!st.path) return;
  if (st.gerando) { st.pendente = true; return; }
  st.gerando = true;
  $("pulso").classList.add("ativo");
  estado("Gerando…");
  try {
    const r = await invoke("build", { path: st.path, src: texto(), values: Object.entries(st.valores) });
    const reenquadrar = novoArquivo || st.arquivoDoUltimo !== st.path || st.ultimo !== r.kind;
    if (r.kind === "model") {
      const buf = await invoke("last_glb");
      const nomes = await v3.carregar(buf, reenquadrar, v3.clipeAtual());
      temAnimacao = nomes.length > 0;
      const sel = $("t-clip");
      sel.innerHTML = nomes.map((n) => `<option>${esc(n)}</option>`).join("");
      if (temAnimacao) sel.value = v3.clipeAtual();
    } else if (r.kind === "fx") {
      const n = r.emitters.length;
      const buf = await invoke("last_fx");
      const pngs = await Promise.all([...Array(n + 1).keys()].map((i) => invoke("last_png", { i })));
      v3.carregarFx(r, buf, await Promise.all(pngs.slice(0, n).map(imagem)), reenquadrar);
      const fb = r.flipbook;
      await v2.mostrar([{
        name: "flipbook", blob: new Blob([pngs[n]], { type: "image/png" }),
        anim: { frame: [fb.fw, fb.fh], fps: Math.max(1, Math.round(fb.frames / r.duration)), repeat: true, rows: [] },
      }], !reenquadrar);
    } else {
      const lista = await Promise.all(r.items.map(async (it, i) => ({
        name: it.name, anim: it.anim, blob: new Blob([await invoke("last_png", { i })], { type: "image/png" }),
      })));
      await v2.mostrar(lista, !reenquadrar);
    }
    st.ultimo = r.kind;
    st.arquivoDoUltimo = st.path;
    modoPalco(r.kind);
    relatorio(r);
    limparMensagens();
    editor.dispatch({ effects: marcarErro.of(null) });
    estado(`Pronto em ${tempo(r.seconds)}`, "ok");
    $("btn-export").disabled = false;
  } catch (e) {
    const msg = String(e);
    const linha = Number((msg.match(/line (\d+)/i) || [])[1]) || null;
    editor.dispatch({ effects: marcarErro.of(linha) });
    mensagem(msg, "erro", linha);
    estado("Erro no script", "erro");
  } finally {
    st.gerando = false;
    $("pulso").classList.remove("ativo");
    if (st.pendente) { st.pendente = false; gerar(); }
  }
}
$("btn-build").onclick = () => gerar();

function relatorio(r) {
  const box = $("relatorio");
  if (r.kind === "fx") {
    const total = r.emitters.reduce((a, e) => a + e.amount, 0);
    box.innerHTML = `
      <dl>
        <dt>Duração</dt><dd>${r.duration.toFixed(2)} s, ${r.one_shot ? "toca uma vez" : "em loop"}</dd>
        <dt>Partículas</dt><dd>${num(total)} em ${r.emitters.length} emissor${r.emitters.length > 1 ? "es" : ""}</dd>
        <dt>Flipbook</dt><dd>${r.flipbook.frames} quadros de ${r.flipbook.fw}×${r.flipbook.fh} px</dd>
      </dl>
      <ul class="emissores">${r.emitters.map((e) =>
        `<li><span>${esc(e.name)}</span><span>${e.amount} × ${e.lifetime} s</span>${e.blend === "add" ? `<span class="blend">luz somada</span>` : ""}</li>`).join("")}</ul>`;
    return;
  }
  if (r.kind === "sprites") {
    const linhas = r.items.map((it) => {
      const a = it.anim;
      const det = a ? `, ${a.rows.length} × ${a.columns} quadros de ${a.frame[0]}×${a.frame[1]} a ${a.fps} fps${a.repeat ? "" : ", uma vez"}` : "";
      return `<dt>${esc(it.name || "sprite")}</dt><dd>${it.w}×${it.h} px, ${it.colors} cores${det}</dd>`;
    }).join("");
    box.innerHTML = `<dl><dt>Sprites</dt><dd>${r.items.length}</dd>${linhas}</dl>
      <div class="paleta" id="paleta" aria-label="Paleta do sprite selecionado"></div>
      <p class="paleta-dica">Paleta do sprite selecionado, da cor mais usada à menos usada. Clique para copiar.</p>`;
    desenharPaleta();
    return;
  }
  const rep = r.report, s = rep.size_m || {};
  const checks = Object.entries(rep.checks || {});
  box.innerHTML = `
    ${r.title ? `<p class="dica" style="margin-bottom:6px">${esc(r.title)}</p>` : ""}
    <dl>
      <dt>Triângulos</dt><dd>${num(rep.triangles)}</dd>
      <dt>Tamanho</dt><dd>${s.width} × ${s.height} × ${s.depth} m</dd>
      <dt>Partes</dt><dd>${num(rep.parts)}</dd>
      <dt>Arestas abertas</dt><dd>${num(rep.open_edges)}</dd>
      <dt>GLB</dt><dd>${(r.glb_bytes / 1048576).toFixed(2)} MB</dd>
      ${r.rig ? `<dt>Esqueleto</dt><dd>${r.rig.bones} ossos</dd><dt>Animações</dt><dd>${r.rig.clips.map((c) => `${esc(c.name)} (${c.length} s${c.loop ? ", loop" : ""})`).join(", ") || "nenhuma"}</dd>` : ""}
    </dl>
    ${checks.length ? `<ul class="checks">${checks.map(([k, c]) =>
      `<li class="${c.ok ? "" : "falhou"}">${esc(k)}: ${c.value} (esperado ${c.range?.join("–")})</li>`).join("")}</ul>` : ""}`;
}

// ---------- exportar ----------
$("btn-export").onclick = async () => {
  if (!st.path) return;
  $("btn-export").disabled = true;
  $("pulso").classList.add("ativo");
  estado("Exportando…");
  try {
    const r = await invoke("export", { path: st.path, src: texto(), values: Object.entries(st.valores), zoom: 8 });
    estado(`Exportado: ${r.files.length} arquivos`, "ok");
    const div = document.createElement("div");
    div.className = "msg ok";
    div.textContent = `Exportado em ${r.dir}: ${r.files.join(", ")}`;
    const b = document.createElement("button");
    b.className = "mini";
    b.textContent = "Abrir pasta";
    b.onclick = () => invoke("reveal", { path: r.dir });
    div.appendChild(b);
    limparMensagens();
    $("mensagens").appendChild(div);
  } catch (e) {
    mensagem(String(e), "erro");
    estado("Falha ao exportar", "erro");
  } finally {
    $("btn-export").disabled = false;
    $("pulso").classList.remove("ativo");
  }
};

// ---------- utilitários ----------
function estado(t, cls = "") { const e = $("estado"); e.textContent = t; e.className = "estado " + cls; }
function limparMensagens() { $("mensagens").innerHTML = ""; }
function mensagem(t, cls, linha) {
  limparMensagens();
  const div = document.createElement("div");
  div.className = "msg " + cls;
  div.textContent = t;
  if (linha) {
    const b = document.createElement("button");
    b.className = "mini";
    b.textContent = `Ir para a linha ${linha}`;
    b.onclick = () => irParaLinha(linha);
    div.appendChild(b);
  }
  $("mensagens").appendChild(div);
}
function esc(s) { return String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]); }
function num(n) { return Number(n ?? 0).toLocaleString("pt-BR"); }
function fmt(x, int) { return int ? String(Math.round(x)) : String(Number(x.toPrecision(5))); }
function tempo(s) { return s < 1 ? `${Math.round(s * 1000)} ms` : `${s.toFixed(1)} s`; }

window.addEventListener("beforeunload", (e) => { if (st.path && texto() !== st.salvo) e.preventDefault(); });

// ---------- início ----------
(async () => {
  const arg = await invoke("start_arg");
  if (arg) { st.dir = arg.dir; localStorage.setItem("pasta", arg.dir); if (arg.file) localStorage.setItem("arquivo:" + arg.dir, arg.file); }
  await listar();
  const ultimo = localStorage.getItem("arquivo:" + st.dir);
  if (ultimo && st.arquivos.some((a) => a.path === ultimo)) abrir(ultimo);
})();
