// Painel do assistente: conversa com o Claude sobre o script aberto. O backend roda o laço
// (Claude escreve o script, o app gera e devolve a imagem) e avisa por eventos `ia-evento`.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

const NOMES = {
  "claude-opus-5-5": "Opus 5.5", "claude-sonnet-5-5": "Sonnet 5.5",
  "claude-haiku-5-5": "Haiku 5.5", "claude-fable-5-2": "Fable 5.2",
};

export function criarAssistente({ contexto, aplicarScript }) {
  const $ = (id) => document.getElementById(id);
  const conversas = new Map(); // caminho -> [{papel, html}]
  let atual = null;            // balão da resposta em andamento
  let trabalhando = false;
  let arquivo = "";

  function status(t, ativo = false) {
    $("as-status").textContent = t;
    $("as-status").classList.toggle("ativo", ativo);
  }

  function esc(s) {
    return String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  }
  // só `código` e **negrito**: o resto fica como texto
  function leve(s) {
    return esc(s).replace(/`([^`\n]+)`/g, "<code>$1</code>").replace(/\*\*([^*\n]+)\*\*/g, "<b>$1</b>");
  }

  function lista() {
    if (!conversas.has(arquivo)) conversas.set(arquivo, []);
    return conversas.get(arquivo);
  }

  function desenhar() {
    const box = $("as-msgs");
    const msgs = lista();
    box.querySelectorAll(".as-msg").forEach((e) => e.remove());
    box.querySelector(".as-vazio").hidden = msgs.length > 0;
    for (const m of msgs) {
      const d = document.createElement("div");
      d.className = "as-msg " + m.papel;
      d.innerHTML = m.html;
      box.appendChild(d);
    }
    box.scrollTop = box.scrollHeight;
  }

  function novoBalao(papel, html) {
    const m = { papel, html };
    lista().push(m);
    desenhar();
    return m;
  }

  function atualizarBalao(m) {
    const el = [...$("as-msgs").querySelectorAll(".as-msg")].at(lista().indexOf(m));
    if (el) el.innerHTML = m.html;
    $("as-msgs").scrollTop = $("as-msgs").scrollHeight;
  }

  // ---- eventos do backend ----
  let textoAtual = "";
  let extras = "";
  listen("ia-evento", ({ payload: e }) => {
    if (!atual) return;
    if (e.tipo === "status") status(e.texto, true);
    if (e.tipo === "texto") textoAtual += e.delta;
    if (e.tipo === "script") {
      extras += `<span class="script">✎ ${esc(e.resumo || "script atualizado")}</span>`;
      aplicarScript(e.script);
    }
    atual.html = leve(textoAtual.trim()) + extras;
    atualizarBalao(atual);
  });

  async function enviar(pedido) {
    const ctx = contexto();
    if (!ctx.path) { status("Abra um script primeiro."); return; }
    if (!pedido.trim() || trabalhando) return;
    trabalhando = true;
    $("as-enviar").hidden = true;
    $("as-parar").hidden = false;
    novoBalao("usuario", esc(pedido));
    textoAtual = "";
    extras = "";
    atual = novoBalao("assistente", "…");
    status("Pensando…", true);
    try {
      const r = await invoke("ia_pedir", { path: ctx.path, nome: ctx.nome, src: ctx.src, pedido });
      if (!textoAtual.trim()) textoAtual = r.texto;
      const u = r.uso;
      atual.html = leve(textoAtual.trim()) + extras +
        `<span class="uso">${r.scripts} versão(ões) do script · tokens: ${u.entrada.toLocaleString("pt-BR")} de entrada (${u.cache.toLocaleString("pt-BR")} do cache), ${u.saida.toLocaleString("pt-BR")} de saída</span>`;
      atualizarBalao(atual);
      status("Pronto. Ctrl+Z no editor desfaz; Ctrl+S salva.");
    } catch (err) {
      atual.papel = "assistente erro";
      atual.html = esc(String(err));
      desenhar();
      status("Erro");
      if (String(err).includes("credenciais")) abrirConfig(true);
    } finally {
      atual = null;
      trabalhando = false;
      $("as-enviar").hidden = false;
      $("as-parar").hidden = true;
    }
  }

  $("as-form").onsubmit = (ev) => {
    ev.preventDefault();
    const t = $("as-texto").value;
    $("as-texto").value = "";
    enviar(t);
  };
  $("as-texto").addEventListener("keydown", (ev) => {
    if (ev.key === "Enter" && !ev.shiftKey) { ev.preventDefault(); $("as-form").requestSubmit(); }
  });
  $("as-parar").onclick = () => { invoke("ia_parar"); status("Parando depois desta etapa…", true); };
  $("as-nova").onclick = async () => {
    if (trabalhando) return;
    await invoke("ia_limpar", { path: contexto().path });
    conversas.set(arquivo, []);
    desenhar();
    status("Conversa nova.");
  };
  $("as-recolher").onclick = () => {
    const r = $("assistente").classList.toggle("recolhido");
    $("as-recolher").setAttribute("aria-expanded", String(!r));
  };

  // ---- configuração ----
  async function lerConfig() {
    const c = await invoke("ia_config");
    $("as-modelo").value = c.modelo;
    $("as-esforco").value = c.esforco;
    const fonte = {
      app: "Usando a <b>chave salva no app</b>.",
      ambiente: "Usando as credenciais do ambiente (<b>ANTHROPIC_API_KEY</b> ou <b>ant auth login</b>).",
      nenhuma: "Nenhuma credencial encontrada. Cole uma chave de API abaixo (crie em console.anthropic.com) ou faça <b>ant auth login</b> num terminal e reabra o app.",
    }[c.credencial];
    $("as-cred").innerHTML = `${fonte} Modelo atual: ${esc(NOMES[c.modelo] || c.modelo)}. Cada pedido é cobrado na sua conta da API.`;
    return c;
  }
  function abrirConfig(v) {
    $("as-config").hidden = !v;
    $("as-cfg").setAttribute("aria-expanded", String(v));
    if (v) lerConfig();
  }
  $("as-cfg").onclick = () => abrirConfig($("as-config").hidden);
  $("as-config").onsubmit = async (ev) => {
    ev.preventDefault();
    try {
      if ($("as-chave").value.trim()) await invoke("ia_salvar_chave", { chave: $("as-chave").value });
      await invoke("ia_salvar_config", { modelo: $("as-modelo").value, esforco: $("as-esforco").value });
      $("as-chave").value = "";
      await lerConfig();
      status("Configuração salva.");
    } catch (err) { status(String(err)); }
  };
  $("as-apagar-chave").onclick = async () => {
    await invoke("ia_salvar_chave", { chave: "" });
    await lerConfig();
    status("Chave apagada.");
  };

  lerConfig().then((c) => { if (c.credencial === "nenhuma") abrirConfig(true); });

  return {
    // troca de arquivo: mostra a conversa daquele arquivo
    arquivo(path) { arquivo = path; desenhar(); },
  };
}
