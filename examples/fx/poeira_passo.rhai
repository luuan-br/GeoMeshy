// Poeira de passo: nuvenzinha que sai dos pés ao correr. Toca uma vez por passo.
fn nuvem() {
    let s = sprite(12, 6);
    s.ellipse(2.5, 3.5, 2.5, 2.2, 0xffffff);
    s.ellipse(6.5, 2.5, 2, 2, 0xffffff);
    s.ellipse(9.5, 3.8, 2.2, 1.8, 0xffffff);
    s.px(9, 1, 0xffffff);
    s
}

fn build() {
    effect("poeira_passo", [
        particles(#{
            name: "poeira", amount: 7, lifetime: 0.55, lifetime_random: 0.3,
            one_shot: true, explosiveness: 0.85,
            shape: "box", extents: [0.12, 0.02, 0.06], offset: [0, 0.04, 0],
            direction: [0, 0.5, -1], spread: 50, velocity: [0.3, 0.8], gravity: [0, 0.5, 0],
            damping: [1, 2], angle: [-15, 15], size: 0.3, size_curve: [[0, 0.5], [0.4, 1], [1, 1.1]],
            color: [[0, 0xe8d8b4, 0.95], [0.6, 0xc9b48e, 0.7], [1, 0xa89474, 0]],
            texture: nuvem(),
        }),
    ], #{ frames: 8, size: 32, anchor: [0.5, 0.8], view: "hd2d" })
}
