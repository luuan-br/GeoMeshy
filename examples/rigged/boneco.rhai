// Boneco com esqueleto e três animações (parado, andar, acenar), exportado como GLB com pele.
// O corpo é uma malha só (SDF): os pesos automáticos fazem cotovelos e joelhos dobrarem suaves.
// Peças rígidas (olhos, sapatos) seguem um osso só, pela opção `bind` de rig(...).
const TITLE = "Boneco animado";
const STYLE = "toon";
const PASSO = 25;      // graus da coxa para frente e para trás ao andar
const ACENO = 30;      // graus do antebraço ao acenar
const RES = 0.012;     // resolução da malha do corpo (menor = mais detalhe, mais lento)

const ROUPA = [0.26, 0.42, 0.78];
const PELE = [0.96, 0.78, 0.62];
const SAPATO = [0.25, 0.16, 0.12];

// pontos do esqueleto (metros); o boneco olha para +z, a esquerda dele é +x
fn p(nome) {
    #{
        quadril: [0, 0.50, 0], coluna: [0, 0.62, 0], peito: [0, 0.76, 0], pescoco: [0, 0.86, 0],
        cabeca: [0, 0.92, 0],
        braco: [0.15, 0.80, 0], antebraco: [0.21, 0.63, 0], mao: [0.27, 0.47, 0],
        coxa: [0.07, 0.48, 0], canela: [0.075, 0.27, 0.01], pe: [0.08, 0.06, 0],
    }[nome]
}
fn x(v, s) { [v[0] * s, v[1], v[2]] }

fn corpo() {
    let partes = [
        sdf::capsule([0, 0.50, 0], [0, 0.76, 0], 0.095),
        sdf::capsule([0, 0.76, 0], [0, 0.88, 0], 0.035),
    ];
    for s in [1, -1] {
        partes.push(sdf::capsule(x(p("braco"), s), x(p("antebraco"), s), 0.034));
        partes.push(sdf::capsule(x(p("antebraco"), s), x(p("mao"), s), 0.03));
        partes.push(sdf::capsule(x(p("coxa"), s), x(p("canela"), s), 0.045));
        partes.push(sdf::capsule(x(p("canela"), s), x(p("pe"), s), 0.038));
    }
    sdf::mesh(sdf::smooth(partes, 0.03), #{ res: global::RES, color: global::ROUPA }).named("corpo").shade_smooth()
}

fn build() {
    let pecas = [corpo(),
        sphere(1, 28, 18, global::PELE).scale(0.11, 0.12, 0.105).move(0, 1.0, 0).named("cabeca").shade_smooth()];
    for s in [1, -1] {
        let lado = if s > 0 { "e" } else { "d" };
        pecas.push(sphere(1, 16, 10, global::PELE).scale(0.04, 0.045, 0.04).move(0.28 * s, 0.43, 0).named("mao").shade_smooth());
        pecas.push(sphere(1, 10, 8, [0.08, 0.07, 0.1]).scale(0.016, 0.022, 0.01).move(0.038 * s, 1.01, 0.1).named("olho_" + lado));
        pecas.push(box(0.075, 0.05, 0.13, global::SAPATO).move(0.08 * s, 0.025, 0.025).named("sapato_" + lado));
    }
    let corpo = join(pecas);

    let sk = skeleton();
    sk.bone("quadril", "", p("quadril"));
    sk.bone("coluna", "quadril", p("coluna"));
    sk.bone("peito", "coluna", p("peito"));
    sk.bone("pescoco", "peito", p("pescoco"));
    sk.bone("cabeca", "pescoco", p("cabeca"), [0, 1.12, 0]);
    sk.bone("braco_e", "peito", p("braco"));
    sk.bone("antebraco_e", "braco_e", p("antebraco"));
    sk.bone("mao_e", "antebraco_e", p("mao"), [0.29, 0.40, 0]);
    sk.bone("coxa_e", "quadril", p("coxa"));
    sk.bone("canela_e", "coxa_e", p("canela"));
    sk.bone("pe_e", "canela_e", p("pe"), [0.08, 0.03, 0.1]);
    sk.mirror_x("_e", "_d");

    // parado: respira e balança de leve
    let parado = clip("parado", 2.0);
    parado.rot("peito", [[0, 0, 0, 0], [1, -3, 0, 0]]);
    parado.rot("cabeca", [[0, 0, 0, 0], [1, 2, 0, 3]]);
    parado.rot("braco_e", [[0, 0, 0, 0], [1, 0, 0, 3]]);
    parado.rot("braco_d", [[0, 0, 0, 0], [1, 0, 0, -3]]);

    // andar: coxas e braços opostos; joelho dobra na passagem; o quadril sobe e desce
    let a = global::PASSO;
    let andar = clip("andar", 1.0);
    andar.rot("coxa_e", [[0, -a, 0, 0], [0.5, a, 0, 0]]);
    andar.rot("coxa_d", [[0, a, 0, 0], [0.5, -a, 0, 0]]);
    andar.rot("canela_e", [[0, 5, 0, 0], [0.25, 10, 0, 0], [0.5, 15, 0, 0], [0.75, 45, 0, 0]]);
    andar.rot("canela_d", [[0, 15, 0, 0], [0.25, 45, 0, 0], [0.5, 5, 0, 0], [0.75, 10, 0, 0]]);
    andar.rot("braco_e", [[0, a * 0.8, 0, 0], [0.5, -a * 0.8, 0, 0]]);
    andar.rot("braco_d", [[0, -a * 0.8, 0, 0], [0.5, a * 0.8, 0, 0]]);
    andar.rot("antebraco_e", [[0, -10, 0, 0], [0.5, -25, 0, 0]]);
    andar.rot("antebraco_d", [[0, -25, 0, 0], [0.5, -10, 0, 0]]);
    andar.pos("quadril", [[0, 0, 0, 0], [0.25, 0, 0.02, 0], [0.5, 0, 0, 0], [0.75, 0, 0.02, 0]]);
    andar.rot("quadril", [[0, 0, 6, 0], [0.5, 0, -6, 0]]);

    // acenar: levanta o braço direito e balança o antebraço
    let w = global::ACENO;
    let acenar = clip("acenar", 1.2);
    acenar.rot("braco_d", [[0, 0, 0, -150], [1.2, 0, 0, -150]]);
    acenar.rot("antebraco_d", [[0, 0, 0, w], [0.3, 0, 0, -w], [0.6, 0, 0, w], [0.9, 0, 0, -w]]);
    acenar.rot("cabeca", [[0, 0, 0, 0], [0.6, 0, -10, -4]]);

    rig(corpo, sk, [parado, andar, acenar], #{
        bind: #{ olho_e: "cabeca", olho_d: "cabeca", sapato_e: "pe_e", sapato_d: "pe_d", cabeca: "cabeca" },
    })
}
