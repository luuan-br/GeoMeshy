// Efeito de partículas. build() devolve particles(...), uma lista delas ou effect(...).
// Exportar gera a cena .tscn da Godot (GPUParticles3D), as texturas e um flipbook PNG.
// Chaves: amount, lifetime, one_shot, explosiveness, shape ("point", "sphere", "box", "ring"),
// radius, offset, direction, spread, velocity, gravity, damping, radial, angle, spin,
// size (m), size_curve, color (0xRRGGBB ou [[t, 0xRRGGBB, alfa], ...]), texture (sprite),
// frames [colunas, linhas], anim_speed, blend ("mix" ou "add").
const QTD = 24;
const VELOCIDADE = 1.5;
const GRAVIDADE = 2.0;

fn ponto() {
    let s = sprite(4, 4);
    s.rect(1, 0, 2, 4, 0xffffff);
    s.rect(0, 1, 4, 2, 0xffffff);
    s
}

fn build() {
    effect("novo_efeito", [
        particles(#{
            name: "brilhos", amount: global::QTD, lifetime: 1.0,
            shape: "sphere", radius: 0.15, direction: [0, 1, 0], spread: 30,
            velocity: [global::VELOCIDADE * 0.6, global::VELOCIDADE], gravity: global::GRAVIDADE,
            size: 0.15, size_curve: [[0, 1], [1, 0.3]],
            color: [[0, 0xfff2b0, 1], [0.6, 0xffc45c, 1], [1, 0xe86c4a, 0]],
            texture: ponto(), blend: "add",
        }),
    ], #{ frames: 8, size: 48, view: "hd2d" })
}
