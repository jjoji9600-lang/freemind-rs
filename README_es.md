<div align="center">
  <img src="assets/app-icon.png" width="112" height="112" alt="Icono de freemind-rs">
  <h1>freemind-rs</h1>
  <p><strong>Una herramienta de mapas mentales ligera escrita en Rust · Compatible de forma nativa con FreeMind <code>.mm</code> · Local y sin conexión · Código abierto MIT</strong></p>
  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README_EN.md">English</a> ·
    <a href="README_ja.md">日本語</a> ·
    <a href="README_ko.md">한국어</a> ·
    <a href="README_zh-TW.md">繁體中文</a> ·
    <strong>Español</strong> ·
    <a href="README_ar.md">العربية</a> ·
    <a href="README_fr.md">Français</a> ·
    <a href="README_ru.md">Русский</a> ·
    <a href="README_hi.md">हिन्दी</a> ·
    <a href="README_pt.md">Português</a>
  </p>
  <p>
    <a href="https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml"><img src="https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
    <a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest"><img src="https://img.shields.io/github/v/release/jjoji9600-lang/freemind-rs?color=1a73e8" alt="Release"></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-green.svg" alt="MIT License"></a>
    <img src="https://img.shields.io/badge/Rust-1.80%2B-orange?logo=rust&logoColor=white" alt="Rust 1.80+">
    <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20%7C%20macOS%20%7C%20Android-6b7280" alt="Plataformas compatibles">
  </p>
  <img src="assets/screenshot.png" alt="Ventana principal de freemind-rs">
</div>

## 🤖 Deja que la IA diseñe tu mapa mental

**Copia este prompt en tu asistente de IA para que diseñe un mapa mental por ti:**

```text
Eres un experto en diseño de mapas mentales. Primero lee y sigue estrictamente la habilidad skills/freemind-rs-cli/SKILL.md (https://github.com/jjoji9600-lang/freemind-rs/blob/main/skills/freemind-rs-cli/SKILL.md).

Diseña un mapa mental claro y bien estructurado para el tema o material que te doy y crea un archivo .mm que FreeMind / freemind-rs pueda abrir:
1. Extrae 4–7 ramas de primer nivel alrededor del tema central, cada una con 2–5 subpuntos concretos; usa palabras clave breves en lugar de párrafos largos y mantén una profundidad de unos 4 niveles como máximo.
2. Organiza el contenido con lógica (qué / por qué / cómo / riesgos y siguientes pasos) y destaca los puntos clave con colores de nodo o notas cuando sea útil.
3. Guarda el mapa como un archivo .mm nuevo en UTF-8 (nunca sobrescribas archivos existentes), con un nombre basado en el tema.
4. Obtén el binario de freemind-rs (elige la opción que funcione): usa primero un freemind-rs existente (PATH, directorio actual, raíz del repositorio o paquete extraído); si no existe, compílalo con `cargo build --release --locked` (salida en `target/release/freemind-rs(.exe)`) o ejecuta `python skills/freemind-rs-cli/scripts/fetch_latest_release.py` (o descarga manualmente el paquete de tu plataforma en https://github.com/jjoji9600-lang/freemind-rs/releases/latest) para obtener el último binario publicado. Después exporta una vista previa SVG o PNG (`freemind-rs --export svg|png ...`) y confirma código de salida 0 y un archivo de salida existente y no vacío; si ninguna opción está disponible, muestra el XML .mm completo.
5. Termina con un breve resumen de la estructura y las rutas de los archivos .mm y de vista previa generados.

Mi tema es: <indica el tema, el público y la profundidad deseada>
```

> Habilidad: [`skills/freemind-rs-cli/SKILL.md`](skills/freemind-rs-cli/SKILL.md) — incluye todas las opciones de exportación CLI, selección de rama, códigos de salida, verificación de salida y exportación por lotes.

## ✨ Por qué elegir freemind-rs

| Ventaja | Qué ofrece |
| :--- | :--- |
| ⚡ **Nativo y ligero** | Un único ejecutable nativo creado con Rust + egui: sin Electron, Java, Node.js ni WebView. Arranque rápido, tamaño reducido y bajo consumo de recursos. |
| 🧩 **Compatible con FreeMind** | Lee y escribe archivos `.mm` de FreeMind 0.8 / 0.9 / 1.0+ y Freeplane. Detecta UTF-8 / GBK automáticamente. Conserva colores, iconos, notas, texto enriquecido, atributos, flechas, clones, nubes y XML desconocido. |
| 🎨 **Pensado también para el chino** | Renderizado nítido con fuentes del sistema, detección de GBK, búsqueda por pinyin o inicial y normalización simplificado–tradicional. La interfaz está en chino simplificado e inglés; el README está disponible en 11 idiomas. |
| 🖼️ **Texto enriquecido e imágenes** | Fuentes, colores, negrita/cursiva/subrayado, listas, tablas e imágenes por nodo. Pega capturas del portapapeles o archivos de imagen directamente; se guardan en `images/` junto al mapa. |
| 🔒 **Local primero y seguro** | 100 % sin conexión, sin cuentas ni telemetría. Escritura atómica, detección de conflictos por cambios externos, recuperación de borradores, historial de versiones, modo solo lectura y bloqueo de instancia única. |
| 📦 **Flujo de trabajo completo** | Pestañas, vista dividida, modo Enfoque, edición de esquema dedicada, plegado por niveles, filtros condicionales, buscar y reemplazar, paleta de comandos, vista previa de impresión y una amplia importación/exportación. |

## 🖼️ Galería

| Texto enriquecido e imágenes | Selector de iconos |
| :---: | :---: |
| ![Texto enriquecido e imágenes](assets/rich.png) | ![Selector de iconos](assets/icon-picker.png) |
| **Editor de texto enriquecido** | **Plegar / desplegar un nivel** |
| ![Editor de texto enriquecido](assets/rich-editor.png) | ![Botones de plegado por niveles](assets/fold-level-buttons.png) |

## ⬇️ Descarga

Obtén la última versión en **[Releases](https://github.com/jjoji9600-lang/freemind-rs/releases/latest)**. GitHub Actions compila automáticamente todas las plataformas en cada versión:

| Plataforma | Archivo | Notas |
| :--- | :--- | :--- |
| Windows x64 | `freemind-rs-windows-x86_64.zip` | Portátil; descomprime y ejecuta |
| Windows x64 | `freemind-rs-*-windows-x86_64-setup.exe` | Instalador opcional por usuario, sin permisos de administrador |
| Linux x64 | `freemind-rs-linux-x86_64.tar.gz` | Portátil |
| macOS Apple Silicon | `freemind-rs-macos-arm64.zip` | Portátil |
| Android | `freemind-rs-*-android-debug.apk` | Experimental, firmado en modo debug |
| Sumas de verificación | `SHA256SUMS` | Hashes SHA-256 de todos los archivos |

> Los ejecutables y el instalador de Windows no están firmados (SmartScreen puede avisar). La versión de macOS es un ejecutable sin firma (Gatekeeper puede bloquear la primera apertura). El APK de Android está firmado en modo debug. Descarga desde Releases y verifica con `SHA256SUMS`.

## 🚀 Primeros pasos en 30 segundos

1. **Empieza escribiendo**: el nodo raíz provisional «Tema central» se sustituye por completo por tu tema.
2. `Tab` añade un nodo hijo, `Enter` añade un hermano y `Shift+Enter` inserta un hermano encima. Mientras editas, `Tab` también confirma el texto y crea un nuevo hijo.
3. Arrastra un nodo: suéltalo en el borde superior o inferior de un destino para convertirlo en hermano, en el centro para convertirlo en hijo, o a la izquierda/derecha de la raíz para cambiar la rama de lado. Mantén `Ctrl` al arrastrar para copiar. Cerca del borde del lienzo, la vista se desplaza sola.
4. Haz clic derecho en un nodo o en el lienzo vacío para abrir el menú completo; al seleccionar un nodo aparece una barra rápida en la parte inferior.
5. `Ctrl+F` busca nodos, `Ctrl+Shift+P` abre la paleta de comandos y `F1` muestra todos los atajos.

## 🧰 Funciones principales

### Edición y contenido

- **Lienzo y esquema sincronizados**: panel de esquema a la izquierda y editor de esquema dedicado; selección múltiple, selección por marco, color / iconos / nubes / borrado en lote.
- **Nodos con texto enriquecido y notas**: fuentes, colores, negrita/cursiva, subrayado, tachado, enlaces, listas, tablas e imágenes; panel de notas fijo en la parte inferior.
- **Imágenes**: pega capturas del portapapeles o archivos PNG / JPEG / GIF / WebP / BMP; se guardan en `images/` junto al mapa.
- **Búsqueda, reemplazo y filtros**: título / notas, mapa completo / rama actual, regex y distinción de mayúsculas; filtros por icono, color, hora y atributos con lógica AND / OR.
- **Deshacer / rehacer**: historial detallado; las operaciones complejas se revierten en un solo paso.

### Vistas y productividad

- **Pestañas + vista dividida**: reordena pestañas arrastrando, fíjalas y ciérralas con el botón central; compara mapas en paralelo y copia nodos arrastrando entre ellos.
- **Modo Enfoque**: usa cualquier nodo como raíz temporal, con navegación por migas de pan y `Esc` para salir.
- **Plegado por niveles**: plegar / desplegar un nivel, expandir hasta los niveles 1–4, mostrar solo la ruta actual y restaurar el estado anterior.
- **Minimapa, cuadrícula de puntos y temas**: interfaz clara / oscura, varios temas de mapa y colores personalizados.
- **Interacciones fluidas**: zoom suave con la rueda, desplazamiento automático al arrastrar cerca del borde, añadido rápido al pasar el cursor, guía inicial, avisos toast al guardar/exportar y memoria de tamaño y posición de la ventana.

### Archivos, exportación y seguridad

- **Archivos**: guardado sin pérdida en `.mm`; los atributos y elementos XML desconocidos se conservan tal cual y lo que no puede conservarse por completo se confirma antes de guardar.
- **Importación**: `.mm`, OPML, Markdown, JSON, CSV, TXT con sangría, HTML estructurado, árbol de directorios y XMind.
- **Exportación**: SVG, PDF, PNG, JPEG, HTML de un solo archivo sin conexión, Markdown y OPML; exportación por lotes con `--export` desde la línea de comandos.
- **Impresión**: vista previa, A4 / A3, márgenes, zoom y paginación; impresora del sistema o impresión a archivo.
- **Seguridad de datos**: escritura atómica, detección de cambios externos y conflictos entre instancias, recuperación de borradores y restauración de versiones; totalmente sin conexión, sin telemetría.

## 🧩 Compatibilidad con FreeMind

- Lee y escribe `.mm` de FreeMind 0.8 / 0.9 / 1.0+ y Freeplane; guarda `.mm` estándar en UTF-8 que FreeMind / Freeplane pueden abrir directamente.
- Admite texto de nodo, plegado, posición izquierda/derecha, colores y fondos, enlaces, estilos, fuentes, iconos, nubes, bordes, títulos y notas con texto enriquecido, atributos y flechas; también `attribute_registry` / `attribute_layout`, `patterns.xml`, `.mmfilter` y nodos clonados.
- Detecta automáticamente UTF-8 (con BOM) y GB18030 / GBK.
- Consulta la [matriz de compatibilidad](freemind-rs-plan/COMPATIBILITY.md) (en chino) para ver todos los campos y límites conocidos.

## ⌨️ Atajos habituales

| Acción | Atajo |
| :--- | :--- |
| Nuevo / Abrir / Guardar / Guardar como | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| Añadir hijo / hermano / hermano encima | `Tab` (o `Insert`) / `Enter` / `Shift+Enter` |
| Editar nodo / confirmar / nueva línea / cancelar | `F2` o doble clic / `Enter` / `Shift+Enter` / `Esc` |
| Buscar / Buscar y reemplazar / Paleta de comandos / Ayuda | `Ctrl+F` / `Ctrl+H` / `Ctrl+Shift+P` / `F1` |
| Copiar / Cortar / Pegar / Duplicar rama rápido | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` / `Ctrl+D` |
| Deshacer / Rehacer | `Ctrl+Z` / `Ctrl+Y` |
| Ascender / Descender | `Alt+←` / `Alt+→` |
| Mover hermano arriba / abajo | `Alt+↑` / `Alt+↓` |
| Plegar / desplegar nodo actual | `Space` |
| Ajustar a ventana / Acercar / Alejar / 100% | `Ctrl+Shift+F` / `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| Eliminar nodo / Eliminar conservando hijos | `Delete` / `Shift+Delete` |

> En macOS, usa `Cmd` en lugar de `Ctrl`. Consulta `F1` o la paleta de comandos para ver y personalizar todos los atajos.

## 💻 Exportación desde la línea de comandos

```bash
freemind-rs --export svg  assets/demo.mm demo.svg
freemind-rs --export pdf  assets/demo.mm demo.pdf --notes-appendix
freemind-rs --export png  assets/demo.mm demo.png --scale 2 --transparent
freemind-rs --export html assets/demo.mm demo.html
```

Admite `svg` / `pdf` / `png` / `jpeg` / `html` / `md` / `opml` sin abrir una ventana. Ejecuta `freemind-rs --help` para ver todas las opciones.

## 🛠️ Compilar y probar

Requiere Rust 1.80 o superior.

```bash
git clone https://github.com/jjoji9600-lang/freemind-rs.git
cd freemind-rs

cargo run --release -- assets/demo.mm   # ejecutar la aplicación
cargo test                              # más de 500 pruebas automatizadas
cargo build --release                   # genera target/release/freemind-rs(.exe)
```

- CI se ejecuta en Windows / Linux / macOS: formato, Clippy, comprobación de características y pruebas.
- El flujo de Release genera automáticamente el ZIP portátil / instalador de Windows, Linux, macOS Apple Silicon y el APK debug de Android, además de `SHA256SUMS`.
- La exportación a PDF incrusta Noto Sans SC (SIL Open Font License 1.1; consulta [OFL-NotoSansSC.txt](assets/fonts/OFL-NotoSansSC.txt)). El proyecto experimental de Android está en `android/`.

## 📚 Documentación

- 🤖 AI CLI Skill (English): [skills/freemind-rs-cli/SKILL.md](skills/freemind-rs-cli/SKILL.md)
- [Manual completo anterior (chino, archivado)](README_FULL_ZH.md) · [Full archived manual (English)](README_FULL_EN.md)
- [Registro de cambios](freemind-rs-plan/CHANGELOG.md) · [Matriz de compatibilidad](freemind-rs-plan/COMPATIBILITY.md) · [Plan de pruebas](freemind-rs-plan/TEST_PLAN.md)
- [Historial de versiones](RELEASES.md) · [RELEASES_EN](RELEASES_EN.md) · [TODO / hoja de ruta](freemind-rs-TODO.md)

## 📄 Licencia

- Código e iconos dibujados por el proyecto: [MIT License](LICENSE).
- Noto Sans SC incluida en las exportaciones PDF: [SIL Open Font License 1.1](assets/fonts/OFL-NotoSansSC.txt).
- FreeMind es un proyecto independiente. Este proyecto no está afiliado a FreeMind; `.mm` es su formato público y la compatibilidad se implementa de forma independiente.

<div align="center">
  <p><strong>Si freemind-rs te resulta útil, ¡danos una Star ⭐ o abre un Issue / PR!</strong></p>
  <p><a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest">Descargar la última versión</a> · <a href="README.md">简体中文</a></p>
</div>
