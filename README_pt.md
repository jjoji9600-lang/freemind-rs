<div align="center">
  <img src="assets/app-icon.png" width="112" height="112" alt="Ícone do freemind-rs">
  <h1>freemind-rs</h1>
  <p><strong>Uma ferramenta leve de mapas mentais escrita em Rust · Compatível nativamente com FreeMind <code>.mm</code> · Local e offline · Código aberto MIT</strong></p>
  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README_EN.md">English</a> ·
    <a href="README_ja.md">日本語</a> ·
    <a href="README_ko.md">한국어</a> ·
    <a href="README_zh-TW.md">繁體中文</a> ·
    <a href="README_es.md">Español</a> ·
    <a href="README_ar.md">العربية</a> ·
    <a href="README_fr.md">Français</a> ·
    <a href="README_ru.md">Русский</a> ·
    <a href="README_hi.md">हिन्दी</a> ·
    <strong>Português</strong>
  </p>
  <p>
    <a href="https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml"><img src="https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
    <a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest"><img src="https://img.shields.io/github/v/release/jjoji9600-lang/freemind-rs?color=1a73e8" alt="Release"></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-green.svg" alt="MIT License"></a>
    <img src="https://img.shields.io/badge/Rust-1.80%2B-orange?logo=rust&logoColor=white" alt="Rust 1.80+">
    <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20%7C%20macOS%20%7C%20Android-6b7280" alt="Plataformas suportadas">
  </p>
  <img src="assets/screenshot.png" alt="Janela principal do freemind-rs">
</div>

## 🤖 Deixe a IA projetar seu mapa mental

**Copie este prompt para a sua IA e deixe que ela projete um mapa mental para você:**

```text
Você é um especialista em design de mapas mentais. Primeiro leia e siga rigorosamente a skill skills/freemind-rs-cli/SKILL.md (https://github.com/jjoji9600-lang/freemind-rs/blob/main/skills/freemind-rs-cli/SKILL.md).

Projete um mapa mental claro e bem estruturado para o tema ou material que eu fornecer e crie um arquivo .mm que o FreeMind / freemind-rs consiga abrir:
1. Extraia 4–7 ramos de primeiro nível em torno do tema central, cada um com 2–5 subpontos concretos; use palavras-chave curtas em vez de parágrafos longos e mantenha a profundidade em cerca de 4 níveis no máximo.
2. Organize o conteúdo com lógica (o quê / por quê / como / riscos e próximos passos) e destaque pontos-chave com cores de nó ou notas quando for útil.
3. Salve o mapa como um novo arquivo .mm em UTF-8 (nunca sobrescreva arquivos existentes), nomeado a partir do tema.
4. Obtenha o binário do freemind-rs (escolha a opção que funcionar): prefira um freemind-rs já disponível (PATH, diretório atual, raiz do repositório ou pacote extraído); se não houver, compile com `cargo build --release --locked` (saída em `target/release/freemind-rs(.exe)`) ou execute `python skills/freemind-rs-cli/scripts/fetch_latest_release.py` (ou baixe manualmente o pacote da sua plataforma em https://github.com/jjoji9600-lang/freemind-rs/releases/latest) para obter o binário mais recente. Depois exporte uma prévia SVG ou PNG (`freemind-rs --export svg|png ...`) e confirme código de saída 0 e um arquivo de saída existente e não vazio; se nenhuma opção estiver disponível, mostre o XML .mm completo.
5. Termine com um breve resumo da estrutura e informe os caminhos dos arquivos .mm e de prévia gerados.

Meu tema é: <informe o tema, o público e a profundidade desejada>
```

> Skill: [`skills/freemind-rs-cli/SKILL.md`](skills/freemind-rs-cli/SKILL.md) — inclui todas as opções de exportação CLI, seleção de ramo, códigos de saída, verificação de saída e exportação em lote.

## ✨ Por que escolher o freemind-rs

| Destaque | O que você ganha |
| :--- | :--- |
| ⚡ **Nativo e leve** | Um único executável nativo feito com Rust + egui: sem Electron, Java, Node.js ou WebView. Inicialização rápida, tamanho pequeno e baixo uso de recursos. |
| 🧩 **Compatível com FreeMind** | Lê e grava arquivos `.mm` do FreeMind 0.8 / 0.9 / 1.0+ e do Freeplane. Detecta UTF-8 / GBK automaticamente. Preserva cores, ícones, notas, texto rico, atributos, setas, clones, nuvens e XML desconhecido. |
| 🎨 **Feito também para o chinês** | Renderização nítida com fontes do sistema, detecção de GBK, busca por pinyin / inicial e normalização simplificado–tradicional. A interface está em chinês simplificado e inglês; o README está disponível em 11 idiomas. |
| 🖼️ **Texto rico e imagens** | Fontes, cores, negrito/itálico/sublinhado, listas, tabelas e imagens por nó. Cole capturas da área de transferência ou arquivos de imagem diretamente; eles são salvos em `images/` ao lado do mapa. |
| 🔒 **Local em primeiro lugar e seguro** | 100% offline, sem conta e sem telemetria. Gravação atômica, detecção de conflitos por alterações externas, recuperação de rascunhos, histórico de versões, modo somente leitura e bloqueio de instância única. |
| 📦 **Fluxo de trabalho completo** | Abas, exibição dividida, modo Foco, edição de tópicos dedicada, recolhimento por níveis, filtros condicionais, localizar e substituir, paleta de comandos, visualização de impressão e ampla importação/exportação. |

## 🖼️ Galeria

| Texto rico e imagens | Seletor de ícones |
| :---: | :---: |
| ![Texto rico e imagens](assets/rich.png) | ![Seletor de ícones](assets/icon-picker.png) |
| **Editor de texto rico** | **Recolher / expandir um nível** |
| ![Editor de texto rico](assets/rich-editor.png) | ![Botões de recolher por nível](assets/fold-level-buttons.png) |

## ⬇️ Download

Baixe a versão mais recente em **[Releases](https://github.com/jjoji9600-lang/freemind-rs/releases/latest)**. O GitHub Actions compila automaticamente todas as plataformas a cada versão:

| Plataforma | Arquivo | Observações |
| :--- | :--- | :--- |
| Windows x64 | `freemind-rs-windows-x86_64.zip` | Portátil; extraia e execute |
| Windows x64 | `freemind-rs-*-windows-x86_64-setup.exe` | Instalador opcional por usuário, sem privilégios de administrador |
| Linux x64 | `freemind-rs-linux-x86_64.tar.gz` | Portátil |
| macOS Apple Silicon | `freemind-rs-macos-arm64.zip` | Portátil |
| Android | `freemind-rs-*-android-debug.apk` | Experimental, assinado em modo debug |
| Verificação | `SHA256SUMS` | Hashes SHA-256 de todos os arquivos |

> Os executáveis e o instalador do Windows não são assinados (o SmartScreen pode avisar). A versão para macOS é um binário sem assinatura (o Gatekeeper pode bloquear a primeira abertura). O APK Android é assinado em modo debug. Baixe em Releases e verifique com `SHA256SUMS`.

## 🚀 Comece em 30 segundos

1. **Comece digitando**: o nó raiz provisório “Tema central” é substituído por inteiro pelo seu tema.
2. `Tab` adiciona um filho, `Enter` adiciona um irmão e `Shift+Enter` insere um irmão acima. Durante a edição, `Tab` também confirma o texto e cria um novo filho.
3. Arraste um nó: solte na borda superior ou inferior de um destino para torná-lo irmão, no centro para torná-lo filho, ou à esquerda/direita da raiz para trocar o lado do ramo. Segure `Ctrl` ao arrastar para copiar. Perto da borda da tela, a visualização se desloca automaticamente.
4. Clique com o botão direito em um nó ou na área vazia para abrir o menu completo; ao selecionar um nó, uma barra rápida aparece na parte inferior.
5. `Ctrl+F` localiza nós, `Ctrl+Shift+P` abre a paleta de comandos e `F1` mostra todos os atalhos.

## 🧰 Recursos principais

### Edição e conteúdo

- **Tela e tópicos sincronizados**: painel de tópicos à esquerda e editor de tópicos dedicado; seleção múltipla, seleção em caixa, cor / ícones / nuvens / exclusão em lote.
- **Nós em texto rico e notas**: fontes, cores, negrito/itálico, sublinhado, tachado, links, listas, tabelas e imagens; painel de notas fixo na parte inferior.
- **Imagens**: cole capturas de tela ou arquivos PNG / JPEG / GIF / WebP / BMP; são salvos em `images/` ao lado do mapa.
- **Busca, substituição e filtros**: título / notas, mapa inteiro / ramo atual, regex e diferenciação de maiúsculas; filtros por ícone, cor, hora e atributos com lógica AND / OR.
- **Desfazer / Refazer**: histórico detalhado; operações complexas voltam em um único passo.

### Visualizações e produtividade

- **Abas + exibição dividida**: arraste para reordenar, fixe abas e feche com o botão central; compare mapas lado a lado e copie nós arrastando entre mapas.
- **Modo Foco**: use qualquer nó como raiz temporária, com navegação em trilha e `Esc` para sair.
- **Recolhimento por níveis**: recolher / expandir um nível, expandir até os níveis 1–4, mostrar apenas o caminho atual e restaurar o estado anterior.
- **Minimapa, grade de pontos e temas**: interface clara / escura, vários temas de mapa e cores personalizadas.
- **Interações suaves**: zoom animado com a roda, deslocamento automático ao arrastar perto da borda, adição rápida ao passar o mouse, guia inicial, avisos toast ao salvar/exportar e memória de posição e tamanho da janela.

### Arquivos, exportação e segurança

- **Arquivos**: gravação `.mm` sem perdas; atributos e elementos XML desconhecidos são preservados como estão, e o que não puder ser preservado é confirmado antes de salvar.
- **Importação**: `.mm`, OPML, Markdown, JSON, CSV, TXT indentado, HTML estruturado, árvore de diretórios e XMind.
- **Exportação**: SVG, PDF, PNG, JPEG, HTML offline em arquivo único, Markdown e OPML; exportação em lote via `--export` na linha de comando.
- **Impressão**: visualização de impressão, A4 / A3, margens, zoom e paginação; impressora do sistema ou impressão em arquivo.
- **Segurança dos dados**: gravação atômica, detecção de alterações externas e conflitos entre instâncias, recuperação de rascunhos e restauração de versões; totalmente offline e sem telemetria.

## 🧩 Compatibilidade com FreeMind

- Lê e grava `.mm` do FreeMind 0.8 / 0.9 / 1.0+ e do Freeplane; salva `.mm` padrão em UTF-8 que o FreeMind / Freeplane abre diretamente.
- Suporta texto do nó, recolhimento, posição esquerda/direita, cores e fundos, links, estilos, fontes, ícones, nuvens, ligações, títulos e notas em texto rico, atributos e setas; também `attribute_registry` / `attribute_layout`, `patterns.xml`, `.mmfilter` e nós clonados.
- Detecta automaticamente UTF-8 (com BOM) e GB18030 / GBK.
- Consulte a [matriz de compatibilidade](freemind-rs-plan/COMPATIBILITY.md) (em chinês) para todos os campos e limites conhecidos.

## ⌨️ Atalhos comuns

| Ação | Atalho |
| :--- | :--- |
| Novo / Abrir / Salvar / Salvar como | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| Adicionar filho / irmão / irmão acima | `Tab` (ou `Insert`) / `Enter` / `Shift+Enter` |
| Editar nó / confirmar / nova linha / cancelar | `F2` ou clique duplo / `Enter` / `Shift+Enter` / `Esc` |
| Localizar / Localizar e substituir / Paleta de comandos / Ajuda | `Ctrl+F` / `Ctrl+H` / `Ctrl+Shift+P` / `F1` |
| Copiar / Recortar / Colar / Duplicar ramo rápido | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` / `Ctrl+D` |
| Desfazer / Refazer | `Ctrl+Z` / `Ctrl+Y` |
| Promover / Rebaixar | `Alt+←` / `Alt+→` |
| Mover irmão para cima / baixo | `Alt+↑` / `Alt+↓` |
| Recolher / expandir nó atual | `Space` |
| Ajustar à janela / Aumentar / Diminuir / 100% | `Ctrl+Shift+F` / `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| Excluir nó / excluir mantendo os filhos | `Delete` / `Shift+Delete` |

> No macOS, use `Cmd` no lugar de `Ctrl`. Consulte `F1` ou a paleta de comandos para ver e personalizar todos os atalhos.

## 💻 Exportação pela linha de comando

```bash
freemind-rs --export svg  assets/demo.mm demo.svg
freemind-rs --export pdf  assets/demo.mm demo.pdf --notes-appendix
freemind-rs --export png  assets/demo.mm demo.png --scale 2 --transparent
freemind-rs --export html assets/demo.mm demo.html
```

Suporta `svg` / `pdf` / `png` / `jpeg` / `html` / `md` / `opml` sem abrir janela. Execute `freemind-rs --help` para todas as opções.

## 🛠️ Compilar e testar

Requer Rust 1.80+.

```bash
git clone https://github.com/jjoji9600-lang/freemind-rs.git
cd freemind-rs

cargo run --release -- assets/demo.mm   # executar o aplicativo
cargo test                              # mais de 500 testes automatizados
cargo build --release                   # gera target/release/freemind-rs(.exe)
```

- O CI roda em Windows / Linux / macOS: formatação, Clippy, verificação de recursos e testes.
- O fluxo Release gera automaticamente o ZIP portátil / instalador do Windows, Linux, macOS Apple Silicon e o APK debug do Android, além de `SHA256SUMS`.
- A exportação PDF incorpora Noto Sans SC (SIL Open Font License 1.1; veja [OFL-NotoSansSC.txt](assets/fonts/OFL-NotoSansSC.txt)). O projeto Android experimental fica em `android/`.

## 📚 Documentação

- 🤖 AI CLI Skill (English): [skills/freemind-rs-cli/SKILL.md](skills/freemind-rs-cli/SKILL.md)
- [Manual completo anterior (chinês, arquivado)](README_FULL_ZH.md) · [Full archived manual (English)](README_FULL_EN.md)
- [Registro de alterações](freemind-rs-plan/CHANGELOG.md) · [Matriz de compatibilidade](freemind-rs-plan/COMPATIBILITY.md) · [Plano de testes](freemind-rs-plan/TEST_PLAN.md)
- [Histórico de versões](RELEASES.md) · [RELEASES_EN](RELEASES_EN.md) · [TODO / roteiro](freemind-rs-TODO.md)

## 📄 Licença

- Código do projeto e ícones desenhados pelo projeto: [MIT License](LICENSE).
- Noto Sans SC incorporada às exportações PDF: [SIL Open Font License 1.1](assets/fonts/OFL-NotoSansSC.txt).
- O FreeMind é um projeto independente. Este projeto não é afiliado ao FreeMind; `.mm` é seu formato público e a compatibilidade é implementada de forma independente.

<div align="center">
  <p><strong>Se o freemind-rs for útil para você, deixe uma Star ⭐ ou abra uma Issue / PR</strong></p>
  <p><a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest">Baixar a versão mais recente</a> · <a href="README.md">简体中文</a></p>
</div>
