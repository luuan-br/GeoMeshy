// Efeito de partículas. Acrescente emissores na lista com particles(#{ ... }),
// por exemplo particles(#{ amount: 20, lifetime: 1.0, velocity: [1, 2], gravity: 2 }).
fn build() {
    effect("efeito", [], #{ frames: 8, size: 64, view: "hd2d" })
}
