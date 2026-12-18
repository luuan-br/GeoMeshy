// Morte sem sangue: o Eco se desfaz em espuma. Bolhas sobem do corpo e estouram,
// e um anel de espuma se espalha no chão. Toca uma vez.
const BOLHAS = 40;

fn bolha() {
    // 3 quadros: bolha inteira, bolha brilhando, estouro
    let s = sprite(24, 8);
    s.ellipse(3.5, 3.5, 3, 3, 0xd8f4ff);
    s.ellipse(3.5, 3.5, 2, 2, -1);
    s.px(2, 2, 0xffffff);
    s.ellipse(11.5, 3.5, 3, 3, 0xffffff);
    s.ellipse(11.5, 3.5, 1.6, 1.6, -1);
    s.px(10, 2, 0xffffff);
    for p in [[16, 0], [22, 0], [16, 6], [22, 6], [19, 0], [19, 7], [16, 3], [23, 4]] {
        s.px(p[0], p[1], 0xffffff);
    }
    s
}

fn espuma() {
    let s = sprite(8, 8);
    s.ellipse(3.5, 4, 3.5, 2.5, 0xffffff);
    s.ellipse(2, 2.5, 2, 2, 0xffffff);
    s.ellipse(5.5, 3, 2, 1.6, 0xffffff);
    s
}

fn build() {
    effect("espuma_morte", [
        particles(#{
            name: "bolhas", amount: global::BOLHAS, lifetime: 1.2, lifetime_random: 0.4,
            one_shot: true, explosiveness: 0.6,
            shape: "box", extents: [0.25, 0.8, 0.12], offset: [0, 0.9, 0],
            direction: [0, 1, 0], spread: 25, velocity: [0.4, 1.0], gravity: [0, 0.6, 0],
            damping: [0.2, 0.5], size: 0.3, size_curve: [[0, 0.4], [0.3, 1], [1, 1.1]],
            color: [[0, 0xffffff, 1], [0.8, 0xc8ecff, 1], [1, 0x9ad8ff, 0.6]],
            texture: bolha(), frames: [3, 1], anim_speed: 1,
        }),
        particles(#{
            name: "chao", amount: 14, lifetime: 1.4, one_shot: true, explosiveness: 0.8,
            shape: "ring", radius: 0.2, inner: 0.1, offset: [0, 0.05, 0],
            direction: [1, 0, 0], spread: 180, velocity: [0.5, 0.9], gravity: 0, damping: [0.6, 0.9],
            size: 0.3, size_curve: [[0, 0.3], [0.3, 1], [1, 0.6]],
            color: [[0, 0xffffff, 1], [0.7, 0xe4f6ff, 0.9], [1, 0xc8ecff, 0]],
            texture: espuma(),
        }),
    ], #{ frames: 12, size: 64, anchor: [0.5, 0.85], view: "hd2d" })
}
