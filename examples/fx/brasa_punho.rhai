// Brasa: punho em chamas (loop). Chamas que sobem e encolhem (cor normal, para não
// estourar em branco sobre chão claro), mais brasas soltas com luz somada.
// Fica preso à mão do personagem no jogo (filho do nó da mão).
const CHAMAS = 18;
const SUBIDA = 1.2;

fn chama() {
    // 4 quadros de 8x8: lambida de fogo que tremula
    let s = sprite(32, 8);
    let formas = [[3, 1, 2], [4, 0, 3], [3, 2, 2], [2, 1, 3]];
    for f in 0..4 {
        let x0 = f * 8;
        let k = formas[f];
        s.ellipse(x0 + 3.5, 5, 3, 2.6, 0xffffff);
        s.ellipse(x0 + k[0], 2.6, 1.5, 2.2, 0xffffff);
        s.rect(x0 + k[1] + 2, k[2], 1, 2, 0xffffff);
    }
    s
}

fn brasa() {
    let s = sprite(2, 2);
    s.rect(0, 0, 2, 2, 0xffffff);
    s
}

fn build() {
    effect("brasa_punho", [
        particles(#{
            name: "chamas", amount: global::CHAMAS, lifetime: 0.5, lifetime_random: 0.3,
            shape: "sphere", radius: 0.08, direction: [0, 1, 0], spread: 15,
            velocity: [global::SUBIDA * 0.6, global::SUBIDA], gravity: [0, 1.5, 0], damping: [0.5, 1],
            size: 0.3, size_curve: [[0, 0.5], [0.25, 1], [1, 0.2]],
            color: [[0, 0xffe27a, 1], [0.3, 0xffa23c, 1], [0.7, 0xe8502e, 0.9], [1, 0x963c50, 0]],
            texture: chama(), frames: [4, 1], anim_speed: 2,
        }),
        particles(#{
            name: "brasas", amount: 8, lifetime: 1.0, lifetime_random: 0.5,
            shape: "sphere", radius: 0.12, direction: [0, 1, 0], spread: 35,
            velocity: [0.6, 1.6], gravity: [0, -0.8, 0], damping: [0.2, 0.6],
            size: 0.075, color: [[0, 0xfff27a, 1], [0.6, 0xffa040, 1], [1, 0xe86c4a, 0]],
            texture: brasa(), blend: "add",
        }),
    ], #{ frames: 10, size: 48, anchor: [0.5, 0.8], view: "hd2d" })
}
