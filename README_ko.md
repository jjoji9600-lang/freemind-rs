<div align="center">
  <img src="assets/app-icon.png" width="112" height="112" alt="freemind-rs 앱 아이콘">
  <h1>freemind-rs</h1>
  <p><strong>Rust로 만든 가벼운 마인드맵 도구 · FreeMind <code>.mm</code> 네이티브 호환 · 로컬 오프라인 · MIT 오픈 소스</strong></p>
  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README_EN.md">English</a> ·
    <a href="README_ja.md">日本語</a> ·
    <strong>한국어</strong> ·
    <a href="README_zh-TW.md">繁體中文</a> ·
    <a href="README_es.md">Español</a> ·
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
    <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20%7C%20macOS%20%7C%20Android-6b7280" alt="지원 플랫폼">
  </p>
  <img src="assets/screenshot.png" alt="freemind-rs 메인 화면">
</div>

## 🤖 AI에게 마인드맵 디자인 맡기기

**아래 프롬프트를 복사해 AI에게 전달하면 마인드맵을 디자인해 줍니다:**

```text
당신은 마인드맵 디자인 전문가입니다. 먼저 스킬 문서 skills/freemind-rs-cli/SKILL.md(https://github.com/jjoji9600-lang/freemind-rs/blob/main/skills/freemind-rs-cli/SKILL.md)를 읽고 엄격히 따르세요.

제가 제공한 주제나 자료를 바탕으로 구조가 명확하고 핵심이 돋보이는 마인드맵을 설계하고, FreeMind / freemind-rs에서 열 수 있는 .mm 파일을 생성하세요:
1. 중심 주제를 기준으로 1단계 가지 4–7개를 만들고 각 가지 아래에 2–5개의 구체적인 항목을 펼치세요. 긴 문장 대신 짧은 키워드를 사용하고 깊이는 보통 4단계 이내로 유지하세요.
2. '무엇 / 왜 / 어떻게 / 위험과 다음 단계' 등의 논리로 내용을 구성하고, 필요한 경우 노드 색상이나 메모로 핵심 항목을 강조하세요.
3. 마인드맵은 새 UTF-8 .mm 파일로 저장하세요(기존 파일 덮어쓰기 금지). 파일 이름은 주제에 맞게 지정하세요.
4. freemind-rs 바이너리 구하기(아무 방법이나 선택): 이미 있는 freemind-rs(PATH, 현재 디렉터리, 저장소 루트, 압축을 푼 패키지)를 우선 사용하고, 없으면 `cargo build --release --locked`로 직접 빌드(결과물 `target/release/freemind-rs(.exe)`)하거나, `python skills/freemind-rs-cli/scripts/fetch_latest_release.py`를 실행(또는 https://github.com/jjoji9600-lang/freemind-rs/releases/latest 에서 해당 플랫폼 패키지를 직접 다운로드)해 최신 릴리스 바이너리를 받으세요. 그런 다음 SVG 또는 PNG 미리보기를 내보내고(`freemind-rs --export svg|png ...`) 종료 코드 0, 출력 파일 존재 및 비어 있지 않음을 확인하세요. 어떤 방법도 불가능하면 전체 .mm XML 내용을 직접 출력하세요.
5. 마지막으로 마인드맵 구조를 간단히 요약하고 생성된 .mm 및 미리보기 파일 경로를 알려주세요.

제 주제: <주제, 대상 독자, 원하는 깊이를 입력하세요>
```

> 스킬 문서: [`skills/freemind-rs-cli/SKILL.md`](skills/freemind-rs-cli/SKILL.md) — CLI 내보내기 옵션, 가지 지정, 종료 코드, 출력 검증, 일괄 내보내기까지 포함합니다.

## ✨ freemind-rs를 선택하는 이유

| 장점 | 내용 |
| :--- | :--- |
| ⚡ **네이티브 경량** | Rust + egui로 만든 단일 네이티브 실행 파일입니다. Electron, Java, Node.js, WebView가 필요 없습니다. 빠른 실행, 작은 용량, 낮은 리소스 사용량. |
| 🧩 **FreeMind 호환** | FreeMind 0.8 / 0.9 / 1.0+ 및 Freeplane의 `.mm` 파일을 바로 읽고 씁니다. UTF-8 / GBK 자동 감지, 색상·아이콘·메모·리치 텍스트·속성·화살표·클론·구름·알 수 없는 XML까지 보존합니다. |
| 🎨 **중국어 환경 최적화** | 시스템 글꼴로 중국어를 선명하게 렌더링합니다. GBK 자동 감지, 병음·첫 글자 검색, 간체/번체 정규화를 지원합니다. 앱 UI는 중국어 간체와 English, README는 11개 언어를 제공합니다. |
| 🖼️ **리치 텍스트와 이미지** | 노드별 글꼴, 색상, 굵게/기울임, 밑줄, 목록, 표, 이미지를 지원합니다. 클립보드 스크린샷이나 일반 이미지 파일을 바로 붙여넣을 수 있으며 이미지는 맵 옆 `images/`에 자동 저장됩니다. |
| 🔒 **로컬 우선, 데이터 안전** | 완전 오프라인, 계정 없음, 텔레메트리 없음. 원자적 쓰기, 외부 변경 충돌 감지, 임시 저장 복구, 버전 기록, 읽기 전용 모드, 단일 인스턴스 편집 잠금. |
| 📦 **끝까지 이어지는 작업 흐름** | 탭, 좌우 분할, 집중 모드, 전용 개요 편집, 단계별 접기, 조건 필터, 찾기 및 바꾸기, 명령 팔레트, 인쇄 미리보기, 다양한 가져오기/내보내기. |

## 🖼️ 화면 갤러리

| 리치 텍스트와 이미지 | 아이콘 선택기 |
| :---: | :---: |
| ![리치 텍스트와 이미지](assets/rich.png) | ![아이콘 선택기](assets/icon-picker.png) |
| **리치 텍스트 편집기** | **한 단계씩 접기 / 펼치기** |
| ![리치 텍스트 편집기](assets/rich-editor.png) | ![단계별 접기 버튼](assets/fold-level-buttons.png) |

## ⬇️ 다운로드

최신 버전은 **[Releases](https://github.com/jjoji9600-lang/freemind-rs/releases/latest)**에서 받으세요. GitHub Actions가 릴리스마다 모든 플랫폼 빌드를 자동으로 생성합니다.

| 플랫폼 | 파일 | 설명 |
| :--- | :--- | :--- |
| Windows x64 | `freemind-rs-windows-x86_64.zip` | 포터블 버전, 압축을 풀고 바로 실행 |
| Windows x64 | `freemind-rs-*-windows-x86_64-setup.exe` | 선택형 사용자별 설치 프로그램, 관리자 권한 불필요 |
| Linux x64 | `freemind-rs-linux-x86_64.tar.gz` | 포터블 버전 |
| macOS Apple Silicon | `freemind-rs-macos-arm64.zip` | 포터블 버전 |
| Android | `freemind-rs-*-android-debug.apk` | 실험적, debug 서명 |
| 체크섬 | `SHA256SUMS` | 모든 산출물의 SHA-256 해시 |

> Windows 실행 파일과 설치 프로그램은 서명되지 않았습니다(SmartScreen 경고 가능). macOS는 서명되지 않은 단독 실행 파일이며(첫 실행 시 Gatekeeper 차단 가능), Android는 debug 서명입니다. Releases에서 다운로드하고 `SHA256SUMS`로 검증하세요.

## 🚀 30초 만에 시작하기

1. 실행 후 **바로 입력**하세요. 자리 표시자 루트 "중심 주제"가 입력한 주제로 통째로 바뀝니다.
2. `Tab`은 하위 노드, `Enter`는 형제 노드, `Shift+Enter`는 위쪽 형제 노드를 추가합니다. 노드를 편집 중일 때도 `Tab`을 누르면 내용을 확정하고 바로 새 하위 노드를 만듭니다.
3. 노드를 끌어서 대상의 위/아래 가장자리에 놓으면 형제, 가운데에 놓으면 하위 노드, 루트의 왼쪽/오른쪽에 놓으면 가지 방향이 바뀝니다. `Ctrl`을 누른 채 끌면 복사됩니다. 캔버스 가장자리로 끌면 자동으로 화면이 이동합니다.
4. 노드나 빈 캔버스를 오른쪽 클릭하면 전체 메뉴가 열립니다. 노드를 선택하면 하단에 빠른 도구막대가 나타납니다.
5. `Ctrl+F`로 검색, `Ctrl+Shift+P`로 명령 팔레트, `F1`로 전체 단축키를 볼 수 있습니다.

## 🧰 핵심 기능

### 편집과 콘텐츠

- **캔버스와 개요 양방향 동기화**: 왼쪽 개요 패널, 전용 개요 편집, 다중 선택, 영역 선택, 일괄 색상/아이콘/구름/삭제.
- **리치 텍스트 노드와 메모**: 글꼴, 글자색, 굵게/기울임, 밑줄, 취소선, 링크, 목록, 표, 이미지. 하단 상시 리치 텍스트 메모 패널.
- **이미지**: 클립보드 스크린샷이나 PNG / JPEG / GIF / WebP / BMP 파일을 바로 붙여넣으면 맵과 같은 위치의 `images/` 폴더에 자동 저장됩니다.
- **찾기, 바꾸기, 필터**: 제목/메모, 전체 맵/현재 가지, 정규식, 대소문자 구분. 아이콘·색상·시간·속성을 AND / OR 조건으로 필터링.
- **실행 취소 / 다시 실행**: 세밀한 기록 관리, 복잡한 작업도 한 번에 되돌리기.

### 보기와 생산성

- **탭 + 좌우 분할**: 탭 끌어서 정렬, 고정, 가운데 클릭으로 닫기. 분할 비교와 맵 간 드래그 복사.
- **집중 모드**: 아무 노드나 임시 루트로 보고, 브레드크럼 탐색, `Esc`로 종료.
- **단계별 접기**: 한 단계씩 접기/펼치기, 1–4단계까지 펼치기, 현재 경로만 보기, 이전 상태 복원.
- **미니맵, 점 격자, 테마**: 라이트/다크 UI, 다양한 맵 테마와 사용자 지정 색상.
- **부드러운 상호작용**: 휠 애니메이션 확대/축소, 드래그 가장자리 자동 이동, 호버 시 빠른 추가, 첫 실행 안내, 저장/내보내기 토스트, 창 위치·크기 기억.

### 파일, 내보내기, 안전성

- **파일**: `.mm` 무손실 저장. 알 수 없는 XML 속성과 요소를 그대로 보존하며, 완전히 보존할 수 없는 내용은 저장 전에 확인합니다.
- **가져오기**: `.mm`, OPML, Markdown, JSON, CSV, 들여쓰기 TXT, 구조화 HTML, 폴더 트리, XMind.
- **내보내기**: SVG, PDF, PNG, JPEG, 오프라인 단일 HTML, Markdown, OPML. 명령줄 일괄 내보내기 `--export` 지원.
- **인쇄**: 인쇄 미리보기, A4 / A3, 여백, 확대/축소, 페이지 나누기. 시스템 프린터 또는 파일로 인쇄.
- **데이터 안전**: 원자적 쓰기, 외부 변경 및 다중 인스턴스 충돌 감지, 저장하지 않은 임시 파일 복구, 버전 기록 비교와 복원. 완전 오프라인, 텔레메트리 없음.

## 🧩 FreeMind 호환성

- FreeMind 0.8 / 0.9 / 1.0+ 및 Freeplane `.mm` 파일을 읽고 쓰며, 표준 UTF-8 `.mm`로 저장해 FreeMind / Freeplane에서 바로 열 수 있습니다.
- 노드 텍스트, 접기, 좌우 위치, 색상과 배경, 링크, 스타일, 글꼴, 아이콘, 구름, 연결선, 리치 텍스트 제목과 메모, 속성, 화살표를 지원합니다. `attribute_registry` / `attribute_layout`, `patterns.xml`, `.mmfilter`, 클론 노드도 지원합니다.
- UTF-8(BOM 포함)과 GB18030 / GBK 인코딩을 자동으로 감지합니다.
- 전체 필드 목록과 알려진 제한은 [호환성 노트](freemind-rs-plan/COMPATIBILITY.md)(중국어)를 참고하세요.

## ⌨️ 자주 쓰는 단축키

| 작업 | 단축키 |
| :--- | :--- |
| 새로 만들기 / 열기 / 저장 / 다른 이름으로 저장 | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| 하위 노드 / 형제 노드 / 위쪽 형제 추가 | `Tab`(또는 `Insert`) / `Enter` / `Shift+Enter` |
| 노드 편집 / 확인 / 줄 바꿈 / 취소 | `F2` 또는 더블클릭 / `Enter` / `Shift+Enter` / `Esc` |
| 찾기 / 찾기 및 바꾸기 / 명령 팔레트 / 도움말 | `Ctrl+F` / `Ctrl+H` / `Ctrl+Shift+P` / `F1` |
| 복사 / 잘라내기 / 붙여넣기 / 가지 빠른 복제 | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` / `Ctrl+D` |
| 실행 취소 / 다시 실행 | `Ctrl+Z` / `Ctrl+Y` |
| 한 단계 올리기 / 내리기 | `Alt+←` / `Alt+→` |
| 같은 수준 노드 위로 / 아래로 이동 | `Alt+↑` / `Alt+↓` |
| 현재 노드 접기 / 펼치기 | `Space` |
| 창에 맞추기 / 확대 / 축소 / 100% | `Ctrl+Shift+F` / `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| 노드 삭제 / 하위 노드를 남기고 삭제 | `Delete` / `Shift+Delete` |

> macOS에서는 `Ctrl` 대신 `Cmd`를 사용합니다. 전체 단축키는 앱에서 `F1` 또는 명령 팔레트로 확인하고 사용자 지정할 수 있습니다.

## 💻 명령줄 내보내기

```bash
freemind-rs --export svg  assets/demo.mm demo.svg
freemind-rs --export pdf  assets/demo.mm demo.pdf --notes-appendix
freemind-rs --export png  assets/demo.mm demo.png --scale 2 --transparent
freemind-rs --export html assets/demo.mm demo.html
```

`svg` / `pdf` / `png` / `jpeg` / `html` / `md` / `opml`을 지원하며 창을 열지 않고 일괄 내보내기할 수 있습니다. 전체 옵션은 `freemind-rs --help`를 실행하세요.

## 🛠️ 빌드 및 테스트

Rust 1.80 이상이 필요합니다.

```bash
git clone https://github.com/jjoji9600-lang/freemind-rs.git
cd freemind-rs

cargo run --release -- assets/demo.mm   # 앱 실행
cargo test                              # 500개 이상의 자동 테스트
cargo build --release                   # target/release/freemind-rs(.exe) 생성
```

- CI는 Windows / Linux / macOS에서 포맷 검사, Clippy, 기능 검사, 테스트를 실행합니다.
- Release 워크플로가 Windows 포터블/설치 프로그램, Linux, macOS Apple Silicon, Android debug APK와 `SHA256SUMS`를 자동 생성합니다.
- PDF 내보내기에는 Noto Sans SC가 포함됩니다(SIL Open Font License 1.1, [OFL-NotoSansSC.txt](assets/fonts/OFL-NotoSansSC.txt)). 실험적 Android 프로젝트는 `android/`에 있습니다.

## 📚 문서

- 🤖 AI CLI Skill (English): [skills/freemind-rs-cli/SKILL.md](skills/freemind-rs-cli/SKILL.md)
- [전체 구버전 매뉴얼(중국어 아카이브)](README_FULL_ZH.md) · [Full archived manual (English)](README_FULL_EN.md)
- [변경 기록](freemind-rs-plan/CHANGELOG.md) · [호환성 매트릭스](freemind-rs-plan/COMPATIBILITY.md) · [테스트 계획](freemind-rs-plan/TEST_PLAN.md)
- [릴리스 기록](RELEASES.md) · [RELEASES_EN](RELEASES_EN.md) · [TODO / 로드맵](freemind-rs-TODO.md)

## 📄 라이선스

- 프로젝트 코드와 자체 제작 아이콘은 [MIT License](LICENSE)입니다.
- PDF 내보내기에 포함된 Noto Sans SC는 [SIL Open Font License 1.1](assets/fonts/OFL-NotoSansSC.txt)입니다.
- FreeMind는 독립 프로젝트입니다. 이 프로젝트는 FreeMind 공식과 관련이 없으며, `.mm`은 공개 파일 형식으로 독립 구현한 호환 기능입니다.

<div align="center">
  <p><strong>freemind-rs가 도움이 되었다면 Star ⭐ 또는 Issue / PR로 응원해 주세요</strong></p>
  <p><a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest">최신 버전 다운로드</a> · <a href="README.md">简体中文</a></p>
</div>
