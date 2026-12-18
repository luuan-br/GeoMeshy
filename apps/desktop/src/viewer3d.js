// Viewport 3D: three.js com órbita, luz de estúdio e grade. Recebe o GLB em bytes.
import * as THREE from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";

export function criarViewer(el) {
  const renderer = new THREE.WebGLRenderer({ antialias: true });
  renderer.setPixelRatio(window.devicePixelRatio);
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;
  el.appendChild(renderer.domElement);

  const cena = new THREE.Scene();
  cena.background = new THREE.Color(0x1c202a);
  const cam = new THREE.PerspectiveCamera(35, 1, 0.01, 5000);
  cam.position.set(3, 2.2, 4);
  const ctl = new OrbitControls(cam, renderer.domElement);
  ctl.enableDamping = true;

  cena.add(new THREE.HemisphereLight(0xdfe8ff, 0x3a3326, 1.4));
  const sol = new THREE.DirectionalLight(0xfff1dc, 2.2);
  sol.castShadow = true;
  sol.shadow.mapSize.set(2048, 2048);
  cena.add(sol, sol.target);
  const grade = new THREE.GridHelper(10, 20, 0x56607a, 0x343b4c);
  cena.add(grade);

  let modelo = null;
  let fx = null; // { grupo, emissores: [{mesh, attrs, max}], quadros: [[offset por emissor]], dados, info, t }
  let pausado = false;
  let mixer = null;      // animações do modelo com esqueleto
  let clipes = [];
  let acao = null;
  let ossos = null;      // SkeletonHelper
  let velocidade = 1;
  const relogio = new THREE.Clock();
  let raio = 1;
  const loader = new GLTFLoader();

  function tamanho() {
    const w = el.clientWidth, h = el.clientHeight;
    if (!w || !h) return;
    renderer.setSize(w, h, false);
    renderer.domElement.style.width = w + "px";
    renderer.domElement.style.height = h + "px";
    cam.aspect = w / h;
    cam.updateProjectionMatrix();
  }
  new ResizeObserver(tamanho).observe(el);

  function caixaAtual() {
    if (fx) {
      const [lo, hi] = fx.info.bounds;
      return new THREE.Box3(new THREE.Vector3(...lo), new THREE.Vector3(...hi));
    }
    return modelo ? new THREE.Box3().setFromObject(modelo) : null;
  }

  function enquadrar() {
    const caixa = caixaAtual();
    if (!caixa) return;
    const centro = caixa.getCenter(new THREE.Vector3());
    raio = Math.max(caixa.getSize(new THREE.Vector3()).length() / 2, 0.01);
    const dist = raio / Math.sin(THREE.MathUtils.degToRad(cam.fov / 2)) * 1.25;
    const dir = new THREE.Vector3(0.62, 0.45, 0.82).normalize();
    cam.position.copy(centro).addScaledVector(dir, dist);
    cam.near = dist / 200;
    cam.far = dist * 20;
    cam.updateProjectionMatrix();
    ctl.target.copy(centro);
    ctl.update();
  }

  function ajustarCena() {
    const caixa = caixaAtual();
    const tam = caixa.getSize(new THREE.Vector3());
    const centro = caixa.getCenter(new THREE.Vector3());
    const s = Math.max(tam.x, tam.z, 0.1);
    const passo = Math.pow(10, Math.floor(Math.log10(s)));
    const lado = Math.ceil((s * 1.6) / passo) * passo;
    grade.scale.setScalar(lado / 10);
    grade.position.set(centro.x, caixa.min.y, centro.z);
    const r = tam.length();
    sol.position.copy(centro).add(new THREE.Vector3(-0.5, 1, 0.6).multiplyScalar(r));
    sol.target.position.copy(centro);
    const sc = sol.shadow.camera;
    sc.left = sc.bottom = -r; sc.right = sc.top = r;
    sc.near = 0.01; sc.far = r * 4;
    sc.updateProjectionMatrix();
  }

  function limpar() {
    for (const obj of [modelo, fx?.grupo]) {
      if (!obj) continue;
      cena.remove(obj);
      obj.traverse((o) => {
        o.geometry?.dispose();
        [].concat(o.material || []).forEach((m) => { m.uniforms?.map?.value?.dispose(); m.dispose(); });
      });
    }
    modelo = null;
    fx = null;
    if (ossos) { cena.remove(ossos); ossos.dispose?.(); ossos = null; }
    mixer = null;
    clipes = [];
    acao = null;
  }

  async function carregar(buf, reenquadrar, clipeAtual) {
    const gltf = await loader.parseAsync(buf, "");
    limpar();
    clipes = gltf.animations;
    modelo = gltf.scene;
    modelo.traverse((o) => { if (o.isMesh) { o.castShadow = o.receiveShadow = true; } });
    cena.add(modelo);
    aramado(arame);
    ajustarCena();
    if (reenquadrar) enquadrar();
    if (clipes.length) {
      mixer = new THREE.AnimationMixer(modelo);
      ossos = new THREE.SkeletonHelper(modelo);
      ossos.visible = verOssos;
      cena.add(ossos);
      tocarClipe(clipes.some((c) => nomeClipe(c) === clipeAtual) ? clipeAtual : nomeClipe(clipes[0]));
    }
    return clipes.map(nomeClipe);
  }

  // o exportador acrescenta "-loop" aos clipes que repetem (convenção da Godot)
  const nomeClipe = (c) => c.name.replace(/-loop$/, "");
  let verOssos = false;
  let clipeTocando = null;
  function tocarClipe(nome) {
    if (!mixer) return;
    const c = clipes.find((x) => nomeClipe(x) === nome);
    if (!c) return;
    mixer.stopAllAction();
    acao = mixer.clipAction(c);
    const repete = /-loop$/.test(c.name);
    acao.setLoop(repete ? THREE.LoopRepeat : THREE.LoopPingPong, Infinity);
    acao.play();
    clipeTocando = nome;
  }

  let arame = false;
  function aramado(v) {
    arame = v;
    modelo?.traverse((o) => { if (o.isMesh) [].concat(o.material).forEach((m) => (m.wireframe = v)); });
  }

  // ---------- partículas ----------
  const VERT = `
    attribute vec3 iPos; attribute float iSize; attribute float iRot; attribute vec4 iColor; attribute float iFrame;
    uniform vec2 frames;
    varying vec2 vUv; varying vec4 vColor;
    void main() {
      vec4 mv = modelViewMatrix * vec4(iPos, 1.0);
      float c = cos(iRot), s = sin(iRot);
      vec2 p = position.xy * iSize;
      mv.xy += vec2(p.x * c - p.y * s, p.x * s + p.y * c);
      gl_Position = projectionMatrix * mv;
      float fx = mod(iFrame, frames.x), fy = floor(iFrame / frames.x);
      vUv = vec2((uv.x + fx) / frames.x, 1.0 - ((1.0 - uv.y) + fy) / frames.y);
      vColor = iColor;
    }`;
  const FRAG = `
    uniform sampler2D map;
    varying vec2 vUv; varying vec4 vColor;
    void main() {
      vec4 c = texture2D(map, vUv) * vColor;
      if (c.a < 0.01) discard;
      gl_FragColor = c;
    }`;

  // cada quadro: por emissor, a contagem e 10 floats por partícula
  function indexar(dados, info) {
    const quadros = [];
    let o = 0;
    for (let k = 0; k < info.nframes; k++) {
      const q = [];
      for (let e = 0; e < info.emitters.length; e++) {
        q.push(o);
        o += 1 + dados[o] * 10;
      }
      quadros.push(q);
    }
    return quadros;
  }

  function carregarFx(info, buf, imagens, reenquadrar) {
    limpar();
    const dados = new Float32Array(buf);
    const grupo = new THREE.Group();
    const emissores = info.emitters.map((em, i) => {
      const tex = new THREE.Texture(imagens[i]);
      tex.magFilter = tex.minFilter = THREE.NearestFilter;
      tex.generateMipmaps = false;
      tex.needsUpdate = true;
      const max = em.amount;
      const geo = new THREE.InstancedBufferGeometry();
      const base = new THREE.PlaneGeometry(1, 1);
      geo.index = base.index;
      geo.setAttribute("position", base.attributes.position);
      geo.setAttribute("uv", base.attributes.uv);
      const attrs = {
        iPos: new THREE.InstancedBufferAttribute(new Float32Array(max * 3), 3),
        iSize: new THREE.InstancedBufferAttribute(new Float32Array(max), 1),
        iRot: new THREE.InstancedBufferAttribute(new Float32Array(max), 1),
        iColor: new THREE.InstancedBufferAttribute(new Float32Array(max * 4), 4),
        iFrame: new THREE.InstancedBufferAttribute(new Float32Array(max), 1),
      };
      for (const [k, a] of Object.entries(attrs)) { a.setUsage(THREE.DynamicDrawUsage); geo.setAttribute(k, a); }
      geo.instanceCount = 0;
      const mat = new THREE.ShaderMaterial({
        vertexShader: VERT, fragmentShader: FRAG,
        uniforms: { map: { value: tex }, frames: { value: new THREE.Vector2(em.frames[0], em.frames[1]) } },
        transparent: true, depthWrite: false, side: THREE.DoubleSide,
        blending: em.blend === "add" ? THREE.AdditiveBlending : THREE.NormalBlending,
      });
      const mesh = new THREE.Mesh(geo, mat);
      mesh.frustumCulled = false;
      mesh.renderOrder = i;
      grupo.add(mesh);
      return { mesh, attrs, max };
    });
    cena.add(grupo);
    fx = { grupo, emissores, quadros: indexar(dados, info), dados, info, t: fx?.t ?? 0 };
    if (reenquadrar) fx.t = 0;
    ajustarCena();
    if (reenquadrar) enquadrar();
    mostrarQuadro();
  }

  function mostrarQuadro() {
    const { info, quadros, dados, emissores } = fx;
    const k = Math.floor(fx.t * info.fps) % info.nframes;
    emissores.forEach((em, e) => {
      let o = quadros[k][e];
      const n = Math.min(dados[o++], em.max);
      const a = em.attrs;
      for (let i = 0; i < n; i++, o += 10) {
        a.iPos.array.set(dados.subarray(o, o + 3), i * 3);
        a.iSize.array[i] = dados[o + 3];
        a.iRot.array[i] = dados[o + 4];
        a.iColor.array.set(dados.subarray(o + 5, o + 9), i * 4);
        a.iFrame.array[i] = dados[o + 9];
      }
      for (const at of Object.values(a)) at.needsUpdate = true;
      em.mesh.geometry.instanceCount = n;
    });
  }

  renderer.setAnimationLoop(() => {
    const dt = relogio.getDelta();
    if (mixer && !pausado) mixer.update(dt * velocidade);
    if (fx && !pausado) {
      // efeitos de uma vez ganham uma pausa curta antes de repetir
      const ciclo = fx.info.duration + (fx.info.one_shot ? 0.4 : 0);
      fx.t = (fx.t + dt * velocidade) % ciclo;
      if (fx.t < fx.info.duration) mostrarQuadro();
      else fx.emissores.forEach((em) => (em.mesh.geometry.instanceCount = 0));
    }
    ctl.update();
    renderer.render(cena, cam);
  });
  tamanho();
  return {
    carregar,
    carregarFx,
    pausar: (v) => (pausado = v),
    tocarClipe,
    clipeAtual: () => clipeTocando,
    ossos: (v) => { verOssos = v; if (ossos) ossos.visible = v; },
    velocidade: (v) => (velocidade = v),
    enquadrar,
    aramado,
    grade: (v) => (grade.visible = v),
  };
}
