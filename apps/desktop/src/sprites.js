// Visualizador 2D: folhas de animação com linha do tempo, onion skin, grade de pixels,
// inspetor de pixel (coordenada no quadro e cor) e prévia lado a lado para tiles.
//
// Cada item: { name, img, anim } com anim = { frame: [w, h], fps, repeat, rows: [nomes] }
// ou null (imagem parada; o tamanho do quadro pode ser informado à mão).

export function criarSprites(el, aoMudarPaleta) {
  const $ = (id) => el.querySelector("#" + id);
  const tela = $("sprite-tela");
  const canvas = $("sprite-canvas");
  const ctx = canvas.getContext("2d");
  const ctl = {
    zoom: $("s-zoom"), grade: $("s-grade"), onion: $("s-onion"), lado: $("s-lado"), fundo: $("s-fundo"),
    manual: $("s-manual"), qw: $("s-qw"), qh: $("s-qh"), fps: $("s-fps"),
  };
  let itens = [];
  let atual = 0;
  let quadro = 0;
  let linha = 0;
  let tocando = true;
  let timer = null;
  let mouse = null; // pixel sob o mouse, no quadro

  const num = (e) => Math.max(0, parseInt(e.value || "0", 10) || 0);
  const item = () => itens[atual];

  // grade de quadros do item atual (anim declarada, informada à mão ou a imagem inteira)
  function grade() {
    const it = item();
    if (!it) return null;
    const { img } = it;
    if (it.anim) {
      const [w, h] = it.anim.frame;
      return { w, h, cols: Math.max(1, Math.floor(img.width / w)), rows: Math.max(1, Math.floor(img.height / h)), nomes: it.anim.rows };
    }
    const w = Math.min(num(ctl.qw) || img.width, img.width);
    const h = Math.min(num(ctl.qh) || img.height, img.height);
    return { w, h, cols: Math.max(1, Math.floor(img.width / w)), rows: Math.max(1, Math.floor(img.height / h)), nomes: [] };
  }

  function fps() {
    return Math.min(60, Math.max(1, Number(ctl.fps.value) || item()?.anim?.fps || 8));
  }

  // ---- desenho ----
  const tint = document.createElement("canvas");
  const tctx = tint.getContext("2d");
  function quadroTingido(g, q, cor) {
    tint.width = g.w;
    tint.height = g.h;
    tctx.clearRect(0, 0, g.w, g.h);
    tctx.globalCompositeOperation = "source-over";
    tctx.drawImage(item().img, q * g.w, linha * g.h, g.w, g.h, 0, 0, g.w, g.h);
    tctx.globalCompositeOperation = "source-atop";
    tctx.fillStyle = cor;
    tctx.fillRect(0, 0, g.w, g.h);
    return tint;
  }

  function desenhar() {
    const it = item();
    const g = grade();
    if (!it || !g) return;
    const z = num(ctl.zoom) || 1;
    const rep = ctl.lado.checked ? 3 : 1;
    canvas.width = g.w * z * rep;
    canvas.height = g.h * z * rep;
    const fundo = ctl.fundo.value;
    canvas.classList.toggle("xadrez", fundo === "xadrez");
    ctx.imageSmoothingEnabled = false;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    if (fundo !== "xadrez") { ctx.fillStyle = fundo; ctx.fillRect(0, 0, canvas.width, canvas.height); }
    const sx = quadro * g.w, sy = linha * g.h;
    for (let ty = 0; ty < rep; ty++) {
      for (let tx = 0; tx < rep; tx++) {
        const ox = tx * g.w * z, oy = ty * g.h * z;
        if (ctl.onion.checked && g.cols > 1 && rep === 1) {
          ctx.globalAlpha = 0.35;
          const ant = (quadro - 1 + g.cols) % g.cols, prox = (quadro + 1) % g.cols;
          ctx.drawImage(quadroTingido(g, ant, "#e86c4a"), 0, 0, g.w, g.h, ox, oy, g.w * z, g.h * z);
          ctx.drawImage(quadroTingido(g, prox, "#41a6f6"), 0, 0, g.w, g.h, ox, oy, g.w * z, g.h * z);
          ctx.globalAlpha = 1;
        }
        ctx.drawImage(it.img, sx, sy, g.w, g.h, ox, oy, g.w * z, g.h * z);
      }
    }
    if (ctl.grade.checked && z >= 4) {
      ctx.strokeStyle = "rgba(255,255,255,0.09)";
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (let x = 0; x <= g.w * rep; x++) { ctx.moveTo(x * z + 0.5, 0); ctx.lineTo(x * z + 0.5, canvas.height); }
      for (let y = 0; y <= g.h * rep; y++) { ctx.moveTo(0, y * z + 0.5); ctx.lineTo(canvas.width, y * z + 0.5); }
      ctx.stroke();
    }
    if (rep > 1) {
      ctx.strokeStyle = "rgba(255,196,92,0.5)";
      ctx.strokeRect(g.w * z + 0.5, g.h * z + 0.5, g.w * z, g.h * z);
    }
    if (mouse && rep === 1) {
      ctx.strokeStyle = "#ffc45c";
      ctx.strokeRect(mouse.x * z + 0.5, mouse.y * z + 0.5, z - 1, z - 1);
    }
    $("lt-contador").textContent = `${quadro + 1}/${g.cols}`;
    for (const [i, b] of [...$("lt-quadros").children].entries()) b.classList.toggle("atual", i === quadro);
  }

  // ---- linha do tempo ----
  function montarLinhaTempo() {
    const g = grade();
    const it = item();
    const caixa = $("linha-tempo");
    caixa.hidden = !g || g.cols * g.rows <= 1;
    ctl.manual.hidden = !!it?.anim;
    if (!g) return;
    const linhas = $("lt-linhas");
    linhas.innerHTML = "";
    if (g.rows > 1) {
      for (let r = 0; r < g.rows; r++) {
        const b = document.createElement("button");
        b.className = "mini" + (r === linha ? " atual" : "");
        b.textContent = g.nomes[r] ?? String(r);
        b.title = `Linha ${r}`;
        b.onclick = () => { linha = r; montarLinhaTempo(); desenhar(); };
        linhas.appendChild(b);
      }
    }
    const tira = $("lt-quadros");
    tira.innerHTML = "";
    const k = Math.max(1, Math.floor(40 / g.h));
    for (let q = 0; q < g.cols; q++) {
      const c = document.createElement("canvas");
      c.width = g.w * k;
      c.height = g.h * k;
      const cx = c.getContext("2d");
      cx.imageSmoothingEnabled = false;
      cx.drawImage(it.img, q * g.w, linha * g.h, g.w, g.h, 0, 0, g.w * k, g.h * k);
      const b = document.createElement("button");
      b.className = "lt-quadro";
      b.title = `Quadro ${q + 1}`;
      b.appendChild(c);
      b.onclick = () => { pausar(); quadro = q; desenhar(); };
      tira.appendChild(b);
    }
    if (it?.anim && document.activeElement !== ctl.fps) ctl.fps.value = it.anim.fps;
    $("lt-tocar").textContent = tocando ? "Pausar" : "Tocar";
  }

  function relogio() {
    clearInterval(timer);
    timer = null;
    if (!tocando) return;
    timer = setInterval(() => {
      const g = grade();
      if (!g || g.cols <= 1) return;
      const it = item();
      if (it?.anim && !it.anim.repeat && quadro === g.cols - 1) {
        // animação de uma vez: segura o último quadro um pouco e recomeça
        if (++espera < fps() * 0.6) return;
        espera = 0;
      }
      quadro = (quadro + 1) % g.cols;
      desenhar();
    }, 1000 / fps());
  }
  let espera = 0;

  function tocar() { tocando = true; $("lt-tocar").textContent = "Pausar"; relogio(); }
  function pausar() { tocando = false; $("lt-tocar").textContent = "Tocar"; relogio(); }
  function passo(d) {
    const g = grade();
    if (!g) return;
    pausar();
    quadro = (quadro + d + g.cols) % g.cols;
    desenhar();
  }

  $("lt-tocar").onclick = () => (tocando ? pausar() : tocar());
  $("lt-ant").onclick = () => passo(-1);
  $("lt-prox").onclick = () => passo(1);
  ctl.fps.addEventListener("input", relogio);

  tela.addEventListener("keydown", (e) => {
    const g = grade();
    if (!g) return;
    if (e.key === "ArrowLeft") passo(-1);
    else if (e.key === "ArrowRight") passo(1);
    else if (e.key === "ArrowUp" && g.rows > 1) { linha = (linha - 1 + g.rows) % g.rows; montarLinhaTempo(); desenhar(); }
    else if (e.key === "ArrowDown" && g.rows > 1) { linha = (linha + 1) % g.rows; montarLinhaTempo(); desenhar(); }
    else if (e.key === " ") tocando ? pausar() : tocar();
    else return;
    e.preventDefault();
  });

  // ---- inspetor ----
  const leitor = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  let leitorDe = null;
  function corEm(x, y) {
    const it = item();
    if (leitorDe !== it) {
      leitor.canvas.width = it.img.width;
      leitor.canvas.height = it.img.height;
      leitor.clearRect(0, 0, it.img.width, it.img.height);
      leitor.drawImage(it.img, 0, 0);
      leitorDe = it;
    }
    const d = leitor.getImageData(x, y, 1, 1).data;
    return d[3] === 0 ? null : "#" + [d[0], d[1], d[2]].map((v) => v.toString(16).padStart(2, "0")).join("");
  }
  canvas.addEventListener("mousemove", (e) => {
    const g = grade();
    if (!g || ctl.lado.checked) return;
    const z = num(ctl.zoom) || 1;
    const r = canvas.getBoundingClientRect();
    const x = Math.floor((e.clientX - r.left) / z), y = Math.floor((e.clientY - r.top) / z);
    if (x < 0 || y < 0 || x >= g.w || y >= g.h) return;
    mouse = { x, y };
    const cor = corEm(quadro * g.w + x, linha * g.h + y);
    $("inspetor").innerHTML = `x ${x}, y ${y}` + (cor ? ` <span class="amostra" style="background:${cor}"></span>0x${cor.slice(1)}` : " · transparente");
    desenhar();
  });
  canvas.addEventListener("mouseleave", () => { mouse = null; $("inspetor").textContent = ""; desenhar(); });

  // ---- paleta do item ----
  function paleta() {
    const it = item();
    if (!it) return aoMudarPaleta([]);
    const c = document.createElement("canvas");
    c.width = it.img.width;
    c.height = it.img.height;
    const cx = c.getContext("2d");
    cx.drawImage(it.img, 0, 0);
    const d = cx.getImageData(0, 0, c.width, c.height).data;
    const conta = new Map();
    for (let i = 0; i < d.length; i += 4) {
      if (d[i + 3] === 0) continue;
      const k = (d[i] << 16) | (d[i + 1] << 8) | d[i + 2];
      conta.set(k, (conta.get(k) || 0) + 1);
    }
    const lista = [...conta.entries()].map(([k, n]) => ({ hex: k.toString(16).padStart(6, "0"), n }));
    lista.sort((a, b) => b.n - a.n);
    aoMudarPaleta(lista);
  }

  // ---- itens ----
  function faixaBotoes() {
    const faixa = $("sprite-faixa");
    faixa.innerHTML = "";
    if (itens.length < 2) return;
    itens.forEach((it, i) => {
      const b = document.createElement("button");
      b.textContent = `${it.name} · ${it.img.width}×${it.img.height}`;
      b.className = i === atual ? "atual" : "";
      b.onclick = () => { selecionar(i); };
      faixa.appendChild(b);
    });
  }

  function selecionar(i) {
    atual = i;
    const g = grade();
    if (g) { quadro = Math.min(quadro, g.cols - 1); linha = Math.min(linha, g.rows - 1); }
    faixaBotoes();
    montarLinhaTempo();
    paleta();
    relogio();
    desenhar();
  }

  // folhas sem metadados no padrão HD-2D: 8 linhas de quadros quadrados
  function adivinharQuadro() {
    const it = item();
    if (!it || it.anim) return;
    const img = it.img;
    const lado = img.height / 8;
    if (img.height % 8 === 0 && lado >= 16 && img.width % lado === 0 && img.width >= 2 * lado) {
      ctl.qw.value = ctl.qh.value = img.height / 8;
    } else {
      ctl.qw.value = ctl.qh.value = 0;
    }
  }

  async function mostrar(lista, manter) {
    const nomeAntes = item()?.name;
    itens = await Promise.all(
      lista.map(({ name, blob, anim }) => new Promise((ok, falha) => {
        const img = new Image();
        img.onload = () => ok({ name: name || "sprite", img, anim: anim || null });
        img.onerror = falha;
        img.src = URL.createObjectURL(blob);
      })),
    );
    leitorDe = null;
    const i = manter ? itens.findIndex((x) => x.name === nomeAntes) : -1;
    atual = i >= 0 ? i : 0;
    if (!manter) { quadro = 0; linha = 0; tocando = true; adivinharQuadro(); }
    selecionar(atual);
  }

  for (const e of [ctl.zoom, ctl.grade, ctl.onion, ctl.lado, ctl.fundo]) e.addEventListener("input", desenhar);
  for (const e of [ctl.qw, ctl.qh]) e.addEventListener("input", () => { quadro = 0; linha = 0; montarLinhaTempo(); desenhar(); });
  return { mostrar };
}
