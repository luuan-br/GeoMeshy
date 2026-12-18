// Slime animado (24x24) em 4 direções, com variante de cor por troca de paleta.
// anim(...) diz ao GeoMeshy como a folha se divide: o app mostra a linha do tempo e
// exportar gera o SpriteFrames (.tres) da Godot com uma animação por linha (parado_S...).
const PULO = 5;        // altura do pulo em pixels
const LARGURA = 9;     // meia largura do corpo parado

const VERDE = [0xa7f070, 0x38b764, 0x257179];
const AGUA = [0x73eff7, 0x41a6f6, 0x3b5dc9];

// dir: 0 = S (de frente), 1 = E, 2 = N (de costas), 3 = O
fn slime(dir, squash, lift, cores) {
    let s = sprite(24, 24);
    let rx = global::LARGURA * (1.0 + squash * 0.25);
    let ry = 7.0 * (1.0 - squash * 0.3);
    let cy = 21.0 - ry - lift;
    // sombra no chão, menor quando está no alto
    let sw = max(3.0, rx - lift * 0.6);
    s.ellipse(12, 22, sw, 1.2, 0x333c57);
    s.ball(12, cy, rx, ry, cores);
    s.px(9, (cy - ry * 0.5).to_int(), 0xf4f4f4);
    if dir != 2 {
        let ex = if dir == 1 { 3 } else if dir == 3 { -3 } else { 0 };
        let ey = (cy - 1.0).to_int();
        s.rect(12 + ex - 3, ey, 2, 2, 0x1a1c2c);
        s.rect(12 + ex + 2, ey, 2, 2, 0x1a1c2c);
        if squash > 0.3 { s.hline(12 + ex - 1, ey + 3, 3, 0x1a1c2c); }
    }
    s.outline_sel(0x1a1c2c, 0.3);
    s
}

fn folha(cores) {
    let dirs = ["S", "E", "N", "O"];
    let parado = [];
    let pulo = [];
    for d in 0..4 {
        // parado: respira (achata e estica)
        parado.push([0.0, 0.25, 0.4, 0.25].map(|q| slime(d, q, 0.0, cores)));
        // pulo: agacha, sobe, cai, amassa
        let p = [[0.6, 0.0], [-0.3, 2.0], [-0.4, global::PULO], [-0.2, global::PULO - 1.0], [0.1, 2.0], [0.7, 0.0]];
        pulo.push(p.map(|k| slime(d, k[0], k[1], cores)));
    }
    #{
        parado: anim(parado, #{ fps: 6, rows: dirs }),
        pulo: anim(pulo, #{ fps: 12, repeat: false, rows: dirs }),
    }
}

fn build() {
    let verde = folha(global::VERDE);
    // variante de cor: a mesma folha desenhada com a rampa azul
    let agua = folha(global::AGUA);
    #{
        parado: verde.parado, pulo: verde.pulo,
        parado_agua: agua.parado, pulo_agua: agua.pulo,
    }
}
