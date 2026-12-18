// Sprite 2D em pixel art. build() devolve um sprite, anim(...), uma lista ou um mapa nome -> sprite.
// Cores são 0xRRGGBB; ramp(c) faz [claro, médio, escuro] com luz vinda de cima à esquerda.
// anim(quadros, #{ fps, repeat, rows }) monta a folha; exportar gera o SpriteFrames da Godot.
const TAMANHO = 32;
const RAIO = 10;

fn rosto(piscando) {
    let n = global::TAMANHO;
    let s = sprite(n, n);
    s.ball(n / 2, n / 2, global::RAIO, global::RAIO, ramp(0xf4a97c));
    if piscando {
        s.hline(n / 2 - 4, n / 2 - 1, 3, 0x181425);
        s.hline(n / 2 + 1, n / 2 - 1, 3, 0x181425);
    } else {
        s.px(n / 2 - 3, n / 2 - 1, 0x181425);
        s.px(n / 2 + 2, n / 2 - 1, 0x181425);
    }
    s.outline_sel(0x181425, 0.2);
    s
}

fn build() {
    let aberto = rosto(false);
    #{ piscar: anim([aberto, aberto, aberto, rosto(true)], #{ fps: 4 }) }
}
