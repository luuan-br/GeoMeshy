// Modelo 3D. As constantes numéricas aqui em cima viram sliders no painel Parâmetros.
const TITLE = "Novo modelo";
const ALTURA = 1.2;
const RAIO = 0.35;
const LADOS = 24;

fn build() {
    let r = global::RAIO;
    let base = box(0.9, 0.12, 0.9).move(0, 0.06, 0).named("base");
    let haste = sphere(1, global::LADOS, 12, [0.55, 0.58, 0.64])
        .scale(0.08, global::ALTURA * 0.5, 0.08).move(0, global::ALTURA * 0.5 + 0.1, 0).named("haste");
    let topo = sphere(1, global::LADOS, 16, [0.95, 0.62, 0.30])
        .scale(r, r, r).move(0, global::ALTURA + 0.1, 0).named("topo").shade_smooth();
    join([base, haste, topo])
}
