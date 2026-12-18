// Tile de grama 32x32 que emenda nos quatro lados (confira com "Lado a lado" no app).
// Tudo é desenhado com coordenadas em módulo 32, e a cor final é reduzida à paleta Sweetie 16.
const TAM = 32;
const TUFOS = 26;
const FLORES = 4;

fn pinta(s, x, y, c) { s.px((x + 64) % global::TAM, (y + 64) % global::TAM, c); }

fn build() {
    let n = global::TAM;
    let s = sprite(n, n);
    s.rect(0, 0, n, n, 0x38b764);
    let r = rng(7);
    // manchas mais escuras, em losango pontilhado, que atravessam as bordas
    for i in 0..6 {
        let cx = (r.f() * n).to_int();
        let cy = (r.f() * n).to_int();
        let k = 2 + (r.f() * 4).to_int();
        for dy in -k..=k {
            let w = k - dy.abs();
            for dx in -w..=w {
                if (cx + dx + cy + dy) % 2 == 0 { pinta(s, cx + dx, cy + dy, 0x257179); }
            }
        }
    }
    // tufos: 3 pixels em V, com ponta clara
    for i in 0..global::TUFOS {
        let x = (r.f() * n).to_int();
        let y = (r.f() * n).to_int();
        pinta(s, x, y, 0x257179);
        pinta(s, x - 1, y - 1, 0x257179);
        pinta(s, x + 1, y - 2, 0xa7f070);
        pinta(s, x, y - 1, 0x7fd66a);
    }
    for i in 0..global::FLORES {
        let x = (r.f() * n).to_int();
        let y = (r.f() * n).to_int();
        pinta(s, x, y, 0xffcd75);
        pinta(s, x + 1, y, 0xf4f4f4);
        pinta(s, x, y + 1, 0xf4f4f4);
    }
    s.quantize("sweetie16");
    s
}
