# Como usar o GeoMeshy (Windows)

O GeoMeshy gera modelos 3D a partir de código. Você descreve o objeto num arquivo
de texto (`.geo` ou `.rhai`), roda um comando e recebe imagens de conferência,
arquivos 3D (GLB, OBJ, STL) e um visualizador HTML interativo. Tudo roda na CPU,
sem GPU, sem Blender e sem internet.

---

## 1. Pré-requisitos (instalação única)

| Ferramenta | Para quê | Onde fica |
| --- | --- | --- |
| Rust stable (toolchain `x86_64-pc-windows-gnu`) | compilar o projeto | `%USERPROFILE%\.cargo\bin` |
| MinGW-w64 (WinLibs) | fornece `as.exe`/`dlltool.exe`, exigidos pela dependência `getrandom` | `%USERPROFILE%\winlibs\mingw64\bin` |

As duas pastas precisam estar no **PATH do usuário**. Para conferir, abra um
PowerShell **novo** e rode:

```powershell
cargo --version
Get-Command as, dlltool
```

Se algum não for encontrado, veja [Problemas comuns](#6-problemas-comuns).

### Instalando do zero em outra máquina

1. Baixe `rustup-init.exe` do toolchain GNU:
   <https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-gnu/rustup-init.exe>
   e rode:
   ```powershell
   .\rustup-init.exe -y --profile minimal --default-host x86_64-pc-windows-gnu --default-toolchain stable
   ```
2. Baixe o zip **x86_64 posix-seh ucrt** (sem `llvm`) da última versão do WinLibs em
   <https://github.com/brechtsanders/winlibs_mingw/releases>, extraia em
   `%USERPROFILE%\winlibs` e adicione `%USERPROFILE%\winlibs\mingw64\bin` ao PATH
   do usuário.
3. Feche e abra o terminal.

> Alternativa: instalar o Visual Studio Build Tools (componente "C++ build tools")
> e usar o toolchain MSVC do Rust (`rustup default stable-msvc`). Nesse caso o
> MinGW não é necessário.

---

## 2. Primeira compilação

Na pasta do projeto:

```powershell
cargo build -p geomeshy-cli --bin geomeshy
```

A primeira vez baixa as dependências e leva cerca de 2 minutos. As próximas são
quase instantâneas. Depois disso você pode usar o executável direto:

```powershell
.\target\debug\geomeshy.exe --help
```

> O projeto tem dois executáveis (`geomeshy` e `bench_models`). Por isso,
> com `cargo run` sempre informe `--bin geomeshy`. O comando que aparece no
> README sem essa opção dá erro.

Para rodar os testes:

```powershell
cargo test --offline --workspace
```

---

## 3. Gerando um modelo (`build`)

```powershell
.\target\debug\geomeshy.exe build examples/robot_arm/robot.geo
```

ou, recompilando junto se o código mudou:

```powershell
cargo run --offline -p geomeshy-cli --bin geomeshy -- build examples/robot_arm/robot.geo
```

A saída vai para uma pasta `out/` ao lado do modelo (aqui,
`examples/robot_arm/out/`). Use `--out PASTA` para escolher outro lugar. Vários
modelos podem ser passados de uma vez.

| Arquivo | O que é |
| --- | --- |
| `modelo.png` | folha de conferência com 4 vistas: frente, lado, trás e três-quartos |
| `modelo.html` | visualizador 3D interativo: abra no navegador e gire com o mouse |
| `modelo.glb` | modelo 3D com cores e materiais (Godot, Unity, Blender, three.js) |
| `modelo.obj` / `modelo.stl` | formatos universais (STL serve para impressão 3D) |
| `modelo.json` | relatório: dimensões, triângulos, peças, bordas abertas e verificações |

A linha impressa no terminal resume o resultado:

```
robot.geo: 36 tris, {"width":0.6,"height":1.0,"depth":0.5}, parts=3, open_edges=0, checks=OK
```

`checks=OK` significa que as expectativas declaradas no modelo (por exemplo, a
altura) foram atendidas. **Isso não garante que o modelo esteja bonito:** sempre
olhe o PNG.

> A pasta `out/` está no `.gitignore` e não vai para o git.

---

## 4. Escrevendo seus próprios modelos

### 4.1 Arquivos `.geo`: montagens simples e estáticas

Cada linha declara uma peça. Exemplo de uma mesa (salve como `mesa.geo`):

```
model "Mesa"
style toon
expect height 0.7..0.8

box tampo 1.2 0.05 0.7 #8b5a2b 0 0.725 0
box perna1 0.06 0.7 0.06 #5c3a1a 0.55 0.35 0.3
box perna2 0.06 0.7 0.06 #5c3a1a -0.55 0.35 0.3
box perna3 0.06 0.7 0.06 #5c3a1a 0.55 0.35 -0.3
box perna4 0.06 0.7 0.06 #5c3a1a -0.55 0.35 -0.3
```

Formato de `box`: `box <nome> <largura> <altura> <profundidade> <cor> <x> <y> <z>`.
As medidas estão em metros, o eixo Y aponta para cima e a posição é o **centro**
da peça.

- `model` define o título que aparece na imagem.
- `style` define o estilo de renderização (`toon` ou `studio`).
- `expect` define as verificações automáticas (aqui, a altura total precisa
  ficar entre 0,7 e 0,8 m).

Outras formas seguem o mesmo padrão `<forma> <nome> <dimensões> <cor> <x> <y> <z>`:

| forma | dimensões |
| --- | --- |
| `roundbox` | largura, altura, profundidade, raio do canto |
| `sphere` | raio, segmentos, anéis |
| `cylinder` / `cone` | raio, altura, segmentos |
| `capsule` | raio, altura total, segmentos, anéis |
| `torus` | raio maior, raio do tubo, segmentos, lados do tubo |

- Para girar uma peça, acrescente três ângulos em graus (X, Y, Z) depois da posição.
- Para dar acabamento, acrescente `metal`, `smooth` e/ou `glow` no fim da linha.
- `mirror <origem> <novo_nome> x` espelha uma peça no plano X=0.
- Comentários começam com `//`.
- O `.geo` não tem laços, variáveis nem importação. Para isso, use `.rhai`.

Referência completa: [`docs/geo-language.md`](docs/geo-language.md).

### 4.2 Arquivos `.rhai`: modelos com lógica

Use `.rhai` quando precisar de laços, fórmulas, aleatoriedade com semente ou
importar outros arquivos. O script define uma função `build()` que devolve a
malha:

```rhai
const TITLE = "Robot arm";
const STYLE = "toon";
const EXPECT = #{ height: [0.8, 1.2] };

fn build() {
    join([
        box(0.6, 0.2, 0.5).move(0, 0.1, 0).named("base"),
        box(0.2, 0.6, 0.2, hx(0x4D80CC)).move(0, 0.5, 0).named("arm"),
        box(0.35, 0.2, 0.2, hx(0xCCA633)).move(0, 0.9, 0).named("claw"),
    ])
}
```

Os scripts rodam isolados: não acessam arquivos, rede nem programas do sistema.

### 4.3 Exemplos para usar como ponto de partida

| Quero fazer... | Comece por |
| --- | --- |
| robô articulado | `examples/robot_arm/robot.geo` e `robot_detail.geo` |
| criatura mecânica, evoluindo em etapas | `examples/crab/iter_01_blockout.rhai` → `iter_04_glow.rhai` |
| personagem com equipamento separado | `examples/paladin/paladin.rhai` e `equipment.rhai` |
| animais / mascotes | `examples/animals/` (raposa, coruja, sapo, tartaruga) |
| criatura orgânica | `examples/guardian/guardiao.rhai` |
| construção | `examples/pagoda/pagoda.rhai` |
| terreno / ilha com vila | `examples/island/island.rhai` |
| cenários (outono, inverno, deserto) | `examples/diorama/` |

---

## 5. Outros comandos

Rode `.\target\debug\geomeshy.exe --help` para ver a lista completa. Os mais
úteis:

```powershell
# Renderizar uma única vista em PNG (front, side, back... ou "YAW,PITCH")
.\target\debug\geomeshy.exe render examples/robot_arm/robot.geo -o frente.png --view front --size 800

# Testar uma expressão rápida sem criar arquivo de modelo
.\target\debug\geomeshy.exe eval 'box(1, 0.6, 0.08).named(`placa`)' -o placa.glb --png placa.png

# Comparar duas versões de um modelo (o que mudou, o que sumiu)
.\target\debug\geomeshy.exe compare out/antes/modelo.json out/depois/modelo.json --allow-change garra

# Imagem de apresentação com iluminação realista (precisa do Edge ou do Chrome instalado)
.\target\debug\geomeshy.exe beauty examples/pagoda/pagoda.rhai -o pagoda_bonita.png
```

> **Atenção com aspas no PowerShell:** dentro de `eval`, use crases
> (`` `placa` ``) ou `\"placa\"` para os textos. O PowerShell 5.1 remove aspas
> duplas simples (`"placa"`) ao passar o argumento, e o comando falha com
> `Variable not found`.

### Fluxo de iteração recomendado

1. Gere a versão atual numa pasta de referência:
   `build modelo.rhai --out out/baseline`.
2. Faça a alteração num **novo** arquivo (`iter_02_<o-que-mudou>.rhai`, importando
   o anterior).
3. Gere numa pasta separada: `build iter_02_....rhai --out out/candidate`.
4. Compare as imagens lado a lado e rode `compare` nos JSONs.
5. Repita até as mudanças restantes serem só cosméticas.

Detalhes em [`SKILL.md`](SKILL.md) e [`METHOD.md`](METHOD.md).

---

## 6. Problemas comuns

| Erro | Causa e solução |
| --- | --- |
| `cargo : O termo 'cargo' não é reconhecido` | O Rust não está no PATH. Feche e abra o terminal (inclusive o do VS Code). Se persistir, adicione `%USERPROFILE%\.cargo\bin` ao PATH do usuário. |
| `error calling dlltool 'dlltool.exe': program not found` | O MinGW não está no PATH. Adicione `%USERPROFILE%\winlibs\mingw64\bin` e reabra o terminal. |
| `dlltool could not create import library ... CreateProcess` | O `dlltool` encontrado é o que vem com o Rust, que não tem o `as.exe`. Use o do MinGW (item acima). |
| `could not determine which binary to run` | Faltou `--bin geomeshy` no `cargo run`. |
| `Variable not found: ...` no `eval` | Aspas removidas pelo PowerShell. Veja a nota na seção 5. |
| `Chrome or Edge not found` no `beauty` | Instale um dos dois ou aponte o caminho com `$env:GEOMESHY_BROWSER = "C:\caminho\chrome.exe"`. |
| `--offline` falha na primeira compilação | As dependências ainda não foram baixadas. Rode uma vez sem `--offline`. |
