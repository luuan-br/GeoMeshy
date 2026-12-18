// Minhoca de uma malha só (tubo) com uma corrente de ossos: a onda passa de osso em osso,
// e a pele dobra suave entre eles.
const TITLE = "Minhoca";
const SEGMENTOS = 8;
const ONDA = 10;       // graus de cada osso no pico (as juntas somam: pouco já curva bastante)
const COMPRIMENTO = 1.2;

fn build() {
    let n = global::SEGMENTOS;
    let passo = global::COMPRIMENTO / n;
    let pts = [];
    let raios = [];
    for i in 0..=(n * 4) {
        let k = i.to_float() / (n * 4);
        pts.push([0, 0.07, k * global::COMPRIMENTO]);
        raios.push(0.03 + 0.04 * (k * PI()).sin());
    }
    let corpo = tube(pts, raios, 18, [0.86, 0.48, 0.52]).named("corpo").shade_smooth();
    let olhos = [];
    for s in [1, -1] {
        olhos.push(sphere(1, 10, 8, [0.1, 0.08, 0.1]).scale(0.012, 0.012, 0.012)
            .move(0.022 * s, 0.1, global::COMPRIMENTO - 0.03).named("olho"));
    }
    let sk = skeleton();
    let pai = "";
    for i in 0..n {
        let nome = "seg" + i;
        sk.bone(nome, pai, [0, 0.07, i * passo], [0, 0.07, (i + 1) * passo]);
        pai = nome;
    }
    let rastejar = clip("rastejar", 1.0);
    for i in 0..n {
        let keys = [];
        for q in 0..8 {
            let t = q * 0.125;
            let fase = (t + i.to_float() / n) * 2.0 * PI();
            keys.push([t, 0, global::ONDA * fase.sin(), 0]);
        }
        rastejar.rot("seg" + i, keys);
    }
    rig(join([corpo] + olhos), sk, [rastejar], #{ bind: #{ olho: "seg" + (n - 1) } })
}
