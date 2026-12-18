// GeoMeshy Studio: abas de scripts, editor, geração ao vivo e exportação.
import "./style.css";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save, ask } from "@tauri-apps/plugin-dialog";
import { EditorView, basicSetup } from "codemirror";
import { keymap, Decoration } from "@codemirror/view";
import { EditorState, StateEffect, StateField } from "@codemirror/state";
import { rust } from "@codemirror/lang-rust";
import { oneDark } from "@codemirror/theme-one-dark";
import { criarViewer } from "./viewer3d.js";
import { criarSprites } from "./sprites.js";
import { criarAssistente } from "./assistente.js";
import modeloTpl from "./modelos/modelo.rhai?raw";
import spriteTpl from "./modelos/sprite.rhai?raw";
import fxTpl from "./modelos/fx.rhai?raw";
import modeloVazio from "./modelos/vazio/modelo.rhai?raw";
import spriteVazio from "./modelos/vazio/sprite.rhai?raw";
import fxVazio from "./modelos/vazio/fx.rhai?raw";

const $ = (id) => document.getElementById(id);
const MODELOS = {
  model: { vazio: modeloVazio, exemplo: modeloTpl, nome: "modelo" },
  sprite: { vazio: spriteVazio, exemplo: spriteTpl, nome: "sprite" },
  fx: { vazio: fxVazio, exemplo: fxTpl, nome: "efeito" },
};
const FILTROS = [{ name: "Scripts do GeoMeshy", extensions: ["rhai", "geo"] }];

const st = {
  dir: localStorage.getItem("pasta") || "",
  arquivos: [],
  path: "",        // caminho usado para gerar (o da aba; para aba nova, um caminho na pasta)
  gerando: false,
  pendente: false,
  ultimo: null,    // tipo do último resultado
  arquivoDoUltimo: "",
};

// Cada aba: { id, path (null = ainda não salva), nome, state (do editor, com o histórico de
// desfazer), salvo (texto em disco), crlf, mtime, valores (sliders), params }.
let abas = [];
let ativa = -1;
let seq = 1;
const aba = () => abas[ativa];
const normal = (p) => (p || "").replace(/\\/g, "/").toLowerCase();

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
let carregando = false;
const extensoes = [
  basicSetup,
  rust(),
  oneDark,
  linhaErro,
  EditorView.theme({ "&": { backgroundColor: "#232833" }, ".cm-gutters": { backgroundColor: "#232833" } }),
  keymap.of([
    { key: "Mod-s", run: () => { salvar(); return true; } },
    { key: "Mod-Shift-s", run: () => { salvarComo(); return true; } },
    { key: "Mod-Enter", run: () => { gerar(); return true; } },
  ]),
  EditorView.updateListener.of((u) => {
    if (!u.docChanged || carregando || !aba()) return;
    atualizarTitulo();
    desenharAbas();
    clearTimeout(timerEdicao);
    timerEdicao = setTimeout(async () => { await lerParams(); gerar(); }, 650);
  }),
];
const editor = new EditorView({ parent: $("editor"), state: EditorState.create({ doc: "", extensions: extensoes }) });
const texto = () => editor.state.doc.toString();
const sujo = (a) => !!a && (a === aba() ? texto() : a.state.doc.toString()) !== a.salvo;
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

const AVISO_PALCO = "O resultado do script aparece aqui.";
function modoPalco(tipo, aviso = AVISO_PALCO) {
  const e3d = tipo === "model" || (tipo === "fx" && vistaFx === "3d");
  const e2d = tipo === "sprites" || (tipo === "fx" && vistaFx === "flip");
  $("palco-vazio").hidden = !!tipo;
  $("palco-vazio").textContent = aviso;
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
  contexto: () => ({ path: st.path, nome: nomeExibido(aba()), src: aba() ? texto() : "" }),
  // nova versão escrita pelo assistente: entra no editor como uma edição (Ctrl+Z desfaz)
  aplicarScript: async (script) => {
    if (!aba()) return;
    editor.dispatch({ changes: { from: 0, to: editor.state.doc.length, insert: script } });
    clearTimeout(timerEdicao);
    atualizarTitulo();
    desenharAbas();
    await lerParams();
    gerar();
  },
});

// ---------- pasta ----------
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
  if (!st.dir) { st.arquivos = []; desenharLista(); return; }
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
  const atual = normal(aba()?.path);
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
    b.className = normal(a.path) === atual ? "atual" : "";
    b.onclick = () => abrirArquivo(a.path);
    li.appendChild(b);
    ul.appendChild(li);
  }
}

// ---------- abas ----------
function nomeExibido(a) {
  if (!a) return "";
  if (!a.path) return a.nome;
  return st.arquivos.find((x) => normal(x.path) === normal(a.path))?.rel || a.nome;
}

// caminho para gerar: o arquivo, ou para uma aba nova um caminho (que não existe) na pasta,
// para os imports funcionarem a partir dela
function caminhoDe(a) {
  if (!a) return "";
  if (a.path) return a.path;
  return (st.dir ? st.dir.replace(/[\\/]$/, "") + "/" : "") + a.nome;
}

function criarAba({ path, nome, conteudo, salvo, crlf = false, mtime = 0 }) {
  return {
    id: seq++, path, nome, crlf, mtime, salvo, valores: {}, params: [],
    state: EditorState.create({ doc: conteudo, extensions: extensoes }),
  };
}

function desenharAbas() {
  const box = $("abas");
  box.innerHTML = "";
  abas.forEach((a, i) => {
    const d = document.createElement("div");
    d.className = "aba";
    d.setAttribute("role", "tab");
    d.setAttribute("aria-selected", String(i === ativa));
    d.title = a.path || "Ainda não salvo";
    const nome = document.createElement("button");
    nome.className = "aba-nome";
    nome.innerHTML = esc(a.nome) + (sujo(a) ? `<span class="sujo" title="Não salvo">●</span>` : "");
    nome.onclick = () => ativar(i);
    const x = document.createElement("button");
    x.className = "aba-fechar";
    x.textContent = "×";
    x.title = "Fechar (Ctrl+W)";
    x.setAttribute("aria-label", `Fechar ${a.nome}`);
    x.onclick = () => fecharAba(i);
    d.addEventListener("auxclick", (e) => { if (e.button === 1) fecharAba(i); });
    d.append(nome, x);
    box.appendChild(d);
  });
  const vazio = abas.length === 0;
  $("sem-arquivo").hidden = !vazio;
  $("btn-export").disabled = vazio;
  $("btn-build").disabled = vazio;
}

async function ativar(i) {
  if (aba()) aba().state = editor.state;
  ativa = i;
  const a = aba();
  editor.setState(a.state);
  st.path = caminhoDe(a);
  assistente.arquivo(st.path);
  desenharAbas();
  desenharLista();
  atualizarTitulo();
  salvarSessao();
  await lerParams();
  // se o arquivo mudou no disco enquanto a aba estava escondida, pega a versão nova
  if (a.path) await conferirDisco(a);
  gerar(true);
}

async function abrirArquivo(path) {
  const ja = abas.findIndex((a) => normal(a.path) === normal(path));
  if (ja >= 0) return ativar(ja);
  try {
    const bruto = await invoke("read_text", { path });
    const t = bruto.replace(/\r\n/g, "\n");
    const a = criarAba({
      path, nome: path.split(/[\\/]/).pop(), conteudo: t, salvo: t,
      crlf: bruto.includes("\r\n"), mtime: await invoke("mtime", { path }),
    });
    abas.push(a);
    await ativar(abas.length - 1);
  } catch (e) {
    mensagem(String(e), "erro");
  }
}

async function abrirDialogo() {
  const r = await open({ multiple: true, filters: FILTROS, defaultPath: st.dir || undefined, title: "Abrir scripts" });
  if (!r) return;
  for (const p of [].concat(r)) await abrirArquivo(p);
}
$("btn-abrir").onclick = abrirDialogo;
$("btn-abrir2").onclick = abrirDialogo;

function novo(tipo, vazio) {
  const m = MODELOS[tipo];
  let n = 1;
  while (abas.some((a) => a.nome === `${m.nome}_${n}.rhai`)) n++;
  const conteudo = vazio ? m.vazio : m.exemplo;
  abas.push(criarAba({ path: null, nome: `${m.nome}_${n}.rhai`, conteudo, salvo: "" }));
  fecharMenu();
  ativar(abas.length - 1);
  editor.focus();
}
for (const b of document.querySelectorAll("[data-novo]")) b.onclick = () => novo(b.dataset.novo, !!b.dataset.vazio);

async function fecharAba(i) {
  const a = abas[i];
  if (!a) return;
  if (i === ativa) a.state = editor.state;
  if (sujo(a)) {
    const ok = await ask(`"${a.nome}" tem mudanças não salvas. Fechar mesmo assim?`, {
      title: "Fechar arquivo", kind: "warning", okLabel: "Fechar sem salvar", cancelLabel: "Cancelar",
    });
    if (!ok) return;
  }
  invoke("ia_limpar", { path: caminhoDe(a) }).catch(() => {});
  abas.splice(i, 1);
  if (!abas.length) {
    ativa = -1;
    semArquivo();
    return;
  }
  if (i < ativa) ativa--;
  else if (i === ativa) {
    ativa = -1;
    return ativar(Math.min(i, abas.length - 1));
  }
  desenharAbas();
  salvarSessao();
}

function semArquivo() {
  carregando = true;
  editor.setState(EditorState.create({ doc: "", extensions: extensoes }));
  carregando = false;
  st.path = "";
  st.ultimo = null;
  st.arquivoDoUltimo = "";
  modoPalco(null);
  $("params").innerHTML = `<p class="dica">Constantes numéricas do topo do script (<code>const RAIO = 2.5;</code>) viram sliders aqui.</p>`;
  $("relatorio").innerHTML = `<p class="dica">Nada gerado ainda.</p>`;
  $("btn-gravar").disabled = $("btn-reset").disabled = true;
  limparMensagens();
  estado("");
  assistente.arquivo("");
  desenharAbas();
  desenharLista();
  atualizarTitulo();
  salvarSessao();
}

function atualizarTitulo() {
  const a = aba();
  $("atual").innerHTML = a ? `<b>${esc(nomeExibido(a))}</b>${!a.path ? " · novo" : sujo(a) ? " · não salvo" : ""}` : "";
}

// abas salvas (as novas, sem arquivo, não voltam) e a ativa, para reabrir o app como estava
function salvarSessao() {
  localStorage.setItem("abas", JSON.stringify(abas.filter((a) => a.path).map((a) => a.path)));
  localStorage.setItem("aba-ativa", aba()?.path || "");
}

// ---------- salvar ----------
async function gravar(a, path, t) {
  await invoke("write_text", { path, text: a.crlf ? t.replace(/\n/g, "\r\n") : t });
  a.salvo = t;
  a.mtime = await invoke("mtime", { path });
}

async function salvar() {
  const a = aba();
  if (!a) return;
  if (!a.path) return salvarComo();
  await gravar(a, a.path, texto());
  atualizarTitulo();
  desenharAbas();
  gerar();
}

async function salvarComo() {
  const a = aba();
  if (!a) return false;
  let p = await save({
    defaultPath: (st.dir ? st.dir.replace(/[\\/]$/, "") + "/" : "") + (a.path ? a.path.split(/[\\/]/).pop() : a.nome),
    filters: FILTROS,
    title: "Salvar script",
  });
  if (!p) return false;
  if (!/\.(rhai|geo)$/i.test(p)) p += ".rhai";
  const antigo = caminhoDe(a);
  await gravar(a, p, texto());
  a.path = p;
  a.nome = p.split(/[\\/]/).pop();
  st.path = p;
  if (antigo !== p) invoke("ia_limpar", { path: antigo }).catch(() => {});
  assistente.arquivo(p);
  if (st.dir && normal(p).startsWith(normal(st.dir))) await listar();
  desenharAbas();
  desenharLista();
  atualizarTitulo();
  salvarSessao();
  gerar();
  return true;
}

// recarrega se outro programa (por exemplo o Claude Code) mudar o arquivo da aba ativa
async function conferirDisco(a) {
  const m = await invoke("mtime", { path: a.path });
  if (!m || m === a.mtime) return false;
  a.mtime = m;
  const t = (await invoke("read_text", { path: a.path })).replace(/\r\n/g, "\n");
  if (t === a.salvo) return false;
  if (sujo(a)) {
    mensagem("O arquivo mudou no disco, mas há edições não salvas aqui. Salve para sobrescrever ou feche e reabra a aba para pegar a versão do disco.", "erro");
    return false;
  }
  a.salvo = t;
  if (a === aba()) porTexto(t);
  else a.state = EditorState.create({ doc: t, extensions: extensoes });
  return true;
}
setInterval(async () => {
  const a = aba();
  if (!a || !a.path || st.gerando) return;
  if (await conferirDisco(a)) {
    await lerParams();
    gerar();
  }
}, 1200);

// ---------- menu Novo e atalhos ----------
function fecharMenu() {
  $("menu-novo").hidden = true;
  $("btn-novo").setAttribute("aria-expanded", "false");
}
$("btn-novo").onclick = (e) => {
  e.stopPropagation();
  const abrir = $("menu-novo").hidden;
  $("menu-novo").hidden = !abrir;
  $("btn-novo").setAttribute("aria-expanded", String(abrir));
  if (abrir) $("menu-novo").querySelector("button").focus();
};
document.addEventListener("click", (e) => { if (!e.target.closest(".menu-novo")) fecharMenu(); });
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") fecharMenu();
  if (!(e.ctrlKey || e.metaKey)) return;
  const k = e.key.toLowerCase();
  if (k === "o") { e.preventDefault(); abrirDialogo(); }
  else if (k === "w") { e.preventDefault(); if (aba()) fecharAba(ativa); }
  else if (k === "n") { e.preventDefault(); $("btn-novo").click(); }
  else if (k === "s" && !aba()) e.preventDefault();
  else if (e.key === "Tab" && abas.length > 1) {
    e.preventDefault();
    ativar((ativa + (e.shiftKey ? -1 : 1) + abas.length) % abas.length);
  }
});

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

// ---------- parâmetros ----------
async function lerParams() {
  const a = aba();
  if (!a) return;
  a.params = await invoke("params", { src: texto() });
  for (const k of Object.keys(a.valores)) {
    const p = a.params.find((x) => x.name === k);
    if (!p || p.value === a.valores[k]) delete a.valores[k];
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
  const a = aba();
  const box = $("params");
  const valores = a?.valores || {};
  const mexido = Object.keys(valores).length > 0;
  $("btn-gravar").disabled = !mexido;
  $("btn-reset").disabled = !mexido;
  if (!a || !a.params.length) {
    box.innerHTML = `<p class="dica">Constantes numéricas do topo do script (<code>const RAIO = 2.5;</code>) viram sliders aqui.</p>`;
    return;
  }
  box.innerHTML = "";
  for (const p of a.params) {
    const atual = valores[p.name] ?? p.value;
    const f = faixa(p);
    const row = document.createElement("div");
    row.className = "param" + (p.name in valores ? " mudou" : "");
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
      if (x === p.value) delete valores[p.name]; else valores[p.name] = x;
      row.classList.toggle("mudou", p.name in valores);
      const m = Object.keys(valores).length > 0;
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

$("btn-reset").onclick = () => { if (!aba()) return; aba().valores = {}; desenharParams(); gerar(); };
$("btn-gravar").onclick = async () => {
  const a = aba();
  if (!a) return;
  const novoTexto = await invoke("apply_params", { src: texto(), values: Object.entries(a.valores) });
  a.valores = {};
  porTexto(novoTexto);
  await salvar();
  await lerParams();
};

// ---------- gerar ----------
const AVISO_VAZIO = {
  model: "Modelo vazio: acrescente peças em build(), por exemplo box(0.5, 0.5, 0.5).",
  fx: "Efeito vazio: acrescente emissores com particles(#{ ... }) na lista de effect(...).",
  sprites: "Nada para mostrar ainda.",
};

async function gerar(novoArquivo = false) {
  const a = aba();
  if (!a) return;
  if (st.gerando) { st.pendente = true; return; }
  st.gerando = true;
  $("pulso").classList.add("ativo");
  estado("Gerando…");
  const path = caminhoDe(a);
  try {
    const r = await invoke("build", { path, src: texto(), values: Object.entries(a.valores) });
    if (aba() !== a) return; // trocou de aba enquanto gerava; a nova aba gera de novo
    const reenquadrar = novoArquivo || st.arquivoDoUltimo !== path || st.ultimo !== r.kind;
    if (r.kind === "vazio") {
      st.ultimo = null;
      st.arquivoDoUltimo = path;
      modoPalco(null, AVISO_VAZIO[r.what] || AVISO_PALCO);
      $("relatorio").innerHTML = `<p class="dica">Vazio por enquanto.</p>`;
      limparMensagens();
      editor.dispatch({ effects: marcarErro.of(null) });
      estado(`Pronto em ${tempo(r.seconds)}`, "ok");
      return;
    }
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
    st.arquivoDoUltimo = path;
    modoPalco(r.kind);
    relatorio(r);
    limparMensagens();
    editor.dispatch({ effects: marcarErro.of(null) });
    estado(`Pronto em ${tempo(r.seconds)}`, "ok");
  } catch (e) {
    if (aba() !== a) return;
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
  const a = aba();
  if (!a) return;
  if (!a.path) {
    mensagem("Salve o script antes de exportar: os arquivos vão para a pasta out/ ao lado dele.", "erro");
    if (!(await salvarComo())) return;
  }
  $("btn-export").disabled = true;
  $("pulso").classList.add("ativo");
  estado("Exportando…");
  try {
    const r = await invoke("export", { path: a.path, src: texto(), values: Object.entries(a.valores), zoom: 8 });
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
    $("btn-export").disabled = !aba();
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

// ao fechar a janela com abas não salvas, pergunta antes
getCurrentWindow().onCloseRequested(async (e) => {
  if (aba()) aba().state = editor.state;
  salvarSessao();
  const pendentes = abas.filter(sujo).map((a) => a.nome);
  if (!pendentes.length) return;
  const ok = await ask(`Há mudanças não salvas em: ${pendentes.join(", ")}. Fechar o GeoMeshy Studio mesmo assim?`, {
    title: "Fechar o GeoMeshy Studio", kind: "warning", okLabel: "Fechar sem salvar", cancelLabel: "Cancelar",
  });
  if (!ok) e.preventDefault();
});

// ---------- início ----------
(async () => {
  const arg = await invoke("start_arg");
  if (arg) { st.dir = arg.dir; localStorage.setItem("pasta", arg.dir); }
  await listar();
  // reabre as abas da última vez (e o arquivo passado ao abrir o app, se houver)
  let caminhos = [];
  try { caminhos = JSON.parse(localStorage.getItem("abas") || "[]"); } catch { caminhos = []; }
  if (!caminhos.length) {
    const antigo = localStorage.getItem("arquivo:" + st.dir); // versão anterior guardava só um arquivo
    if (antigo) caminhos = [antigo];
  }
  const ativaAntes = localStorage.getItem("aba-ativa");
  for (const p of caminhos) {
    try {
      if (!(await invoke("mtime", { path: p }))) continue;
      const bruto = await invoke("read_text", { path: p });
      const t = bruto.replace(/\r\n/g, "\n");
      abas.push(criarAba({ path: p, nome: p.split(/[\\/]/).pop(), conteudo: t, salvo: t, crlf: bruto.includes("\r\n"), mtime: await invoke("mtime", { path: p }) }));
    } catch { /* arquivo sumiu: não reabre */ }
  }
  if (arg?.file) {
    await abrirArquivo(arg.file);
    return;
  }
  if (!abas.length) return semArquivo();
  const i = Math.max(0, abas.findIndex((a) => normal(a.path) === normal(ativaAntes)));
  await ativar(i);
})();
