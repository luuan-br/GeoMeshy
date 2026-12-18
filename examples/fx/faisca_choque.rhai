// Faísca: descarga elétrica ao acertar. Explode uma vez: raios curtos que giram e somem,
// mais um brilho central rápido. Luz somada (blend "add").
const QTD = 26;
const VELOCIDADE = 4.5;

fn raio() {
    // 3 quadros de um raio em zigue-zague (6x6 cada)
    let s = sprite(18, 6);
    let pts = [[[0, 5], [2, 3], [3, 4], [5, 0]], [[0, 4], [2, 2], [4, 3], [5, 1]], [[1, 5], [2, 2], [3, 3], [5, 0]]];
    for f in 0..3 {
        let p = pts[f];
        for i in 0..3 {
            s.line(f * 6 + p[i][0], p[i][1], f * 6 + p[i + 1][0], p[i + 1][1], 0xffffff);
        }
    }
    s
}

fn brilho() {
    let s = sprite(8, 8);
    s.rect(3, 0, 2, 8, 0xffffff);
    s.rect(0, 3, 8, 2, 0xffffff);
    s.rect(2, 2, 4, 4, 0xffffff);
    s
}

fn build() {
    effect("faisca_choque", [
        particles(#{
            name: "raios", amount: global::QTD, lifetime: 0.45, one_shot: true, explosiveness: 0.9,
            shape: "sphere", radius: 0.1, offset: [0, 0.9, 0],
            direction: [0, 1, 0], spread: 180, velocity: [global::VELOCIDADE * 0.5, global::VELOCIDADE],
            gravity: 0, damping: [6, 9], angle: [0, 360], spin: [-400, 400],
            size: 0.3, size_curve: [[0, 1], [0.7, 0.8], [1, 0.3]],
            color: [[0, 0xffffff, 1], [0.25, 0xfff27a, 1], [0.7, 0x5ad7ff, 0.9], [1, 0x3a5cff, 0]],
            texture: raio(), frames: [3, 1], blend: "add",
        }),
        particles(#{
            name: "clarao", amount: 3, lifetime: 0.2, one_shot: true, explosiveness: 1,
            offset: [0, 0.9, 0], velocity: 0, gravity: 0, size: 0.5,
            size_curve: [[0, 0.6], [0.3, 1.2], [1, 0.2]], angle: [0, 45],
            color: [[0, 0xffffff, 1], [1, 0xfff27a, 0]],
            texture: brilho(), blend: "add",
        }),
    ], #{ frames: 8, size: 64, view: "hd2d" })
}
