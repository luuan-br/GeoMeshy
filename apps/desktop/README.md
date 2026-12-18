# GeoMeshy Studio

Aplicativo desktop do GeoMeshy (Tauri 2 + three.js). Abre uma pasta de scripts `.rhai`/`.geo`,
edita com destaque de sintaxe e mostra o resultado ao vivo: modelo 3D na viewport, sprites
em pixel art com animação de folha ou efeito de partículas (prévia 3D e flipbook). Sem terminal.

## Uso

- **Abrir pasta…**: escolha a pasta do projeto (por exemplo `examples/`). A lista à esquerda mostra
  os scripts dela; clique para abrir.
- **Abrir arquivo…** (`Ctrl+O`): abre um ou mais scripts de qualquer pasta.
- **Novo** (`Ctrl+N`): cria um script **vazio** ou **com exemplo** de modelo 3D, sprite 2D ou
  partículas. Ele abre numa aba nova, ainda sem arquivo; `Ctrl+S` pergunta onde salvar
  (`Ctrl+Shift+S` salva com outro nome).
- **Abas**: cada arquivo aberto fica numa aba, com o próprio desfazer, sliders e conversa do
  assistente. `×` ou `Ctrl+W` fecha (pergunta se houver mudança não salva), `Ctrl+Tab` troca.
  As abas salvas voltam quando o app é reaberto; ao fechar o app com mudanças não salvas, ele pergunta.
- Ao editar, o script é gerado de novo após uma pausa curta. `Ctrl+S` salva, `Ctrl+Enter` gera.
- **Parâmetros**: cada `const NOME = número;` do topo do script vira um slider. Os sliders mudam só a
  prévia; **Gravar no script** escreve os valores no arquivo.
- **Exportar**: grava em `out/` ao lado do script (GLB, OBJ, STL, PNG, HTML e JSON para modelos;
  PNG nativo e ampliado para sprites).
- **Animação 3D**: modelos que devolvem `rig(...)` tocam na viewport; escolha o clipe em **Animação**,
  ligue **Ossos** para ver o esqueleto e use **Pausar** e **Velocidade**. Exportar grava o GLB com pele
  (a Godot importa com `AnimationPlayer`) e `<nome>_anim.png` com as poses (ver `docs/animation.md`).
- **Partículas**: a aba **3D/Flipbook** alterna entre a simulação e o flipbook em pixel art; **Exportar**
  grava a cena `.tscn` da Godot, as texturas e o flipbook (ver `docs/particles.md`).
- **Assistente** (painel embaixo do editor): peça uma mudança em português. O Claude escreve o
  script inteiro, o app gera o resultado e devolve a ele as medidas e uma imagem (vistas do modelo,
  sprites ampliados ou o flipbook); ele corrige o que vir de errado e termina com um resumo. Cada
  versão entra no editor como uma edição: `Ctrl+Z` desfaz, `Ctrl+S` salva. A conversa é por
  arquivo; **Nova conversa** a esquece.
  - **Credenciais**: em **Configurar**, cole uma chave de API (crie em console.anthropic.com); ela fica
    no Gerenciador de Credenciais do Windows, não em arquivo. Sem chave salva, o app usa
    `ANTHROPIC_API_KEY` ou o login do `ant auth login`.
  - **Modelo e esforço**: Claude Opus 5.5 com esforço alto por padrão. Sonnet 5.5 e Haiku 5.5 são mais
    baratos; Fable 5.2 é o mais capaz e o mais caro. Cada pedido é cobrado na conta da API; o balão
    da resposta mostra os tokens usados (o guia do GeoMeshy no prompt fica em cache entre pedidos).
  - Se o modelo recusar um pedido por engano, a API tenta outro modelo sozinha (fallback do
    servidor; não existe para o Haiku).
- Se outro programa (por exemplo o Claude Code) mudar o arquivo aberto, o app recarrega e gera de novo.
- **Sprites**: scripts com `anim(...)` abrem com a linha do tempo (miniaturas, botões das linhas
  ou direções, tocar e avançar quadro a quadro, setas do teclado). A barra tem **Grade**, **Onion skin**
  (quadro anterior em coral, próximo em azul), **Lado a lado** (3×3, para conferir tiles) e o fundo.
  Passe o mouse no sprite para ver a coordenada no quadro e a cor; o painel Resultado mostra a
  paleta (clique numa cor para copiar `0xRRGGBB`). Folhas sem `anim(...)` no formato HD-2D
  (8 linhas de quadros quadrados) são reconhecidas sozinhas.
- **Exportar** sprites grava também a paleta (`.gpl` e `.png`), um JSON e, para animações, o
  `SpriteFrames` (`.tres`) da Godot.

## Usar por MCP

O app instalado também é um servidor MCP (o mesmo do CLI `geomeshy mcp`):

```
"%LOCALAPPDATA%\GeoMeshy Studio\geomeshy-studio.exe" mcp --workspace <pasta> [--allow-build]
```

Com esse argumento ele não abre janela: conversa por stdio. O botão **Usar com MCP** mostra os
comandos prontos para a pasta aberta (Claude Code e Claude Desktop). As ferramentas leem e escrevem
scripts, geram o resultado com imagem e exportam; veja `docs/agent-pipeline.md`. Se o script estiver
aberto no app, ele recarrega quando o cliente MCP o muda.

## Desenvolver

Requer Rust stable, Node 20+ e WebView2 (já vem no Windows 11).

```bash
cd apps/desktop
npm install
npm run tauri dev     # janela com recarga automática
npm run tauri build   # instalador em src-tauri/target/release/bundle/nsis/
```

O app tem workspace Cargo próprio, então `cargo test --workspace` na raiz não compila o Tauri.
