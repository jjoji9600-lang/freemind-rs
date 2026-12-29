<div align="center">
  <img src="assets/app-icon.png" width="112" height="112" alt="freemind-rs 應用程式圖示">
  <h1>freemind-rs</h1>
  <p><strong>以 Rust 打造的精簡心智圖工具 · 原生相容 FreeMind <code>.mm</code> · 本機離線 · MIT 開源</strong></p>
  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README_EN.md">English</a> ·
    <a href="README_ja.md">日本語</a> ·
    <a href="README_ko.md">한국어</a> ·
    <strong>繁體中文</strong> ·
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
    <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20%7C%20macOS%20%7C%20Android-6b7280" alt="支援平台">
  </p>
  <img src="assets/screenshot.png" alt="freemind-rs 主畫面">
</div>

## 🤖 讓 AI 幫您設計心智圖

**以下提示詞複製給 AI，讓 AI 幫您設計心智圖：**

```text
你是一位心智圖設計專家。請先閱讀並嚴格遵守技能文件 skills/freemind-rs-cli/SKILL.md（https://github.com/jjoji9600-lang/freemind-rs/blob/main/skills/freemind-rs-cli/SKILL.md）。

請根據我提供的主題或資料，為我設計一張結構清晰、重點突出的心智圖，並產生可被 FreeMind / freemind-rs 開啟的 .mm 檔案：
1. 圍繞核心主題提煉 4–7 個一級分支，每個分支下再展開 2–5 個具體要點；使用簡短關鍵詞，避免大段文字，層級一般不超過 4 層。
2. 依「是什麼 / 為什麼 / 怎麼做 / 風險與下一步」等邏輯組織內容，必要時以節點顏色或備註突出重點。
3. 將心智圖儲存為新的 UTF-8 .mm 檔案（不要覆蓋既有檔案），檔案名稱使用主題命名。
4. 取得 freemind-rs 二進位檔（任選其一）：優先使用環境中既有的 freemind-rs（PATH、目前目錄、倉庫根目錄或解壓包內）；沒有則用 `cargo build --release --locked` 自行編譯（產物位於 `target/release/freemind-rs(.exe)`）；也可以執行 `python skills/freemind-rs-cli/scripts/fetch_latest_release.py`（或手動從 https://github.com/jjoji9600-lang/freemind-rs/releases/latest 下載對應平台包）取得最新 Release 二進位檔。接著用它匯出 SVG 或 PNG 預覽（`freemind-rs --export svg|png ...`），確認結束碼為 0 且輸出檔案存在且非空；如果以上方式都不可用，請直接輸出完整的 .mm XML 內容。
5. 最後簡要說明心智圖結構，並告訴我產生的 .mm 與預覽檔案路徑。

我的主題是：<請在這裡填寫你的主題、受眾與期望深度>
```

> 技能文件：[`skills/freemind-rs-cli/SKILL.md`](skills/freemind-rs-cli/SKILL.md) —— 同時包含命令列匯出全部參數、分支選擇、結束碼、輸出校驗與批次匯出說明。

## ✨ 為什麼選擇 freemind-rs

| 特色 | 說明 |
| :--- | :--- |
| ⚡ **原生輕量** | 以 Rust + egui 打造的單一原生執行檔；沒有 Electron、Java、Node.js 或 WebView。啟動快、體積小、資源佔用低。 |
| 🧩 **FreeMind 相容** | 直接讀寫 `.mm`，相容 FreeMind 0.8 / 0.9 / 1.0+ 與 Freeplane；自動辨識 UTF-8 / GBK；保留顏色、圖示、備註、複合文字、屬性、箭頭、複本、雲朵外框與未知 XML。 |
| 🎨 **中文體驗** | 以系統字型清晰呈現中文；自動辨識 GBK；支援拼音／首字母搜尋與簡繁正規化；介面內建簡體中文與 English，README 提供 11 種語言。 |
| 🖼️ **複合文字與圖片** | 節點支援局部字型、顏色、粗斜體、底線、清單、表格與圖片；可直接貼上剪貼簿截圖與常見格式圖片，資源自動隨心智圖儲存到 `images/`。 |
| 🔒 **本機優先，資料安全** | 完全離線、無帳號、無遙測；原子寫入、外部修改衝突偵測、草稿復原、歷史版本、唯讀模式與單一實例編輯鎖。 |
| 📦 **完整工作流程** | 多分頁、左右分割、專注模式、獨立大綱編輯、逐層摺疊、條件篩選、搜尋取代、命令面板、列印預覽與多格式匯入匯出。 |

## 🖼️ 畫面預覽

| 複合文字與圖片 | 圖示選擇器 |
| :---: | :---: |
| ![複合文字與圖片](assets/rich.png) | ![圖示選擇器](assets/icon-picker.png) |
| **複合文字編輯器** | **逐層收起 / 逐層展開** |
| ![複合文字編輯器](assets/rich-editor.png) | ![逐層收起與逐層展開按鈕](assets/fold-level-buttons.png) |

## ⬇️ 下載

前往 **[Releases](https://github.com/jjoji9600-lang/freemind-rs/releases/latest)** 下載最新版本。GitHub Actions 會為每個版本自動建置所有平台產物：

| 平台 | 檔案 | 說明 |
| :--- | :--- | :--- |
| Windows x64 | `freemind-rs-windows-x86_64.zip` | 免安裝版，解壓縮即可使用 |
| Windows x64 | `freemind-rs-*-windows-x86_64-setup.exe` | 可選的使用者安裝程式，免系統管理員權限 |
| Linux x64 | `freemind-rs-linux-x86_64.tar.gz` | 免安裝版 |
| macOS Apple Silicon | `freemind-rs-macos-arm64.zip` | 免安裝版 |
| Android | `freemind-rs-*-android-debug.apk` | 實驗性，debug 簽章 |
| 校驗檔 | `SHA256SUMS` | 所有產物的 SHA-256 校驗碼 |

> Windows 執行檔與安裝程式未簽章（SmartScreen 可能提示），macOS 為未簽章的裸執行檔（首次開啟可能被 Gatekeeper 攔截），Android 為 debug 簽章。請從 Releases 頁面下載，並使用 `SHA256SUMS` 驗證。

## 🚀 30 秒上手

1. 啟動後**直接輸入**：佔位根節點「中心主題」會整體替換成你的主題。
2. `Tab` 新增子節點，`Enter` 新增兄弟節點，`Shift+Enter` 在上方插入兄弟；編輯節點時也可直接按 `Tab` 確認並繼續新增子節點。
3. 拖曳節點：拖到目標上方或下方成為兄弟，拖到中間成為子節點，拖到根節點左右側可切換分支方向；按住 `Ctrl` 拖曳為複製。拖到畫布邊緣會自動平移。
4. 在節點或空白畫布按右鍵開啟完整選單；選取節點後底部會出現快速操作列。
5. `Ctrl+F` 搜尋，`Ctrl+Shift+P` 開啟命令面板，`F1` 查看所有快捷鍵。

## 🧰 核心功能

### 編輯與內容

- **畫布與大綱雙向同步**：左側大綱面板、獨立大綱編輯；多選、框選、批次改色／圖示／雲朵外框／刪除。
- **複合文字節點與備註**：局部字型、文字顏色、粗斜體、底線、刪除線、連結、清單、表格、圖片；底部常駐複合文字備註面板。
- **圖片**：直接貼上剪貼簿截圖或 PNG / JPEG / GIF / WebP / BMP 圖片檔，自動儲存到心智圖同層的 `images/` 目錄。
- **搜尋、取代與篩選**：標題／備註、整張圖／目前分支、正規表達式與大小寫敏感；依圖示、顏色、時間、屬性組合篩選（AND / OR）。
- **復原 / 重做**：細緻的復原歷史，複雜操作一步回溯。

### 檢視與效率

- **多分頁 + 左右分割**：分頁拖曳排序、固定、中鍵關閉；分割檢視對照、跨圖拖曳複製。
- **專注模式**：以任意節點為暫時根節點檢視；麵包屑導覽；`Esc` 返回。
- **階層摺疊**：逐層收起／逐層展開、展開至 1–4 層、僅顯示目前路徑、還原原狀態。
- **縮圖、點陣背景與主題**：淺色／深色介面；多套心智圖主題與自訂配色。
- **流暢互動**：滾輪平滑縮放、拖曳邊緣自動平移、懸停快速新增、新手引導、儲存／匯出 toast 提示、記住視窗位置與大小。

### 檔案、匯出與安全

- **檔案**：`.mm` 無損儲存；未知 XML 屬性與元素原樣保留，無法完整保留的內容會在儲存前確認。
- **匯入**：`.mm`、OPML、Markdown、JSON、CSV、縮排 TXT、結構化 HTML、目錄樹、XMind。
- **匯出**：SVG、PDF、PNG、JPEG、離線單檔 HTML、Markdown、OPML；支援命令列批次匯出 `--export`。
- **列印**：列印預覽、A4 / A3、邊界、縮放、分頁；支援系統印表機或列印到檔案。
- **資料安全**：原子寫入、外部修改與多實例衝突偵測、未儲存草稿復原、歷史版本比對與還原；完全離線，無遙測。

## 🧩 FreeMind 相容性

- 讀寫 `.mm`（FreeMind 0.8 / 0.9 / 1.0+、Freeplane 產生的檔案），儲存為標準 UTF-8 `.mm`，可直接用 FreeMind / Freeplane 開啟。
- 支援節點文字、摺疊、左右位置、顏色與背景、連結、樣式、字型、圖示、雲朵外框、連線、複合文字標題與備註、屬性、箭頭；支援 `attribute_registry` / `attribute_layout`、`patterns.xml`、`.mmfilter` 與複本節點。
- 自動辨識 UTF-8（含 BOM）與 GB18030 / GBK 編碼。
- 完整欄位矩陣與已知限制見 [相容性說明](freemind-rs-plan/COMPATIBILITY.md)（簡體中文）。

## ⌨️ 常用快捷鍵

| 操作 | 快捷鍵 |
| :--- | :--- |
| 新增 / 開啟 / 儲存 / 另存新檔 | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| 新增子節點 / 兄弟節點 / 上方兄弟 | `Tab`（或 `Insert`） / `Enter` / `Shift+Enter` |
| 編輯節點 / 確認 / 換行 / 取消 | `F2` 或雙擊 / `Enter` / `Shift+Enter` / `Esc` |
| 搜尋 / 尋找與取代 / 命令面板 / 說明 | `Ctrl+F` / `Ctrl+H` / `Ctrl+Shift+P` / `F1` |
| 複製 / 剪下 / 貼上 / 快速複製分支 | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` / `Ctrl+D` |
| 復原 / 重做 | `Ctrl+Z` / `Ctrl+Y` |
| 升級 / 降級 | `Alt+←` / `Alt+→` |
| 上移 / 下移同層節點 | `Alt+↑` / `Alt+↓` |
| 摺疊 / 展開目前節點 | `Space` |
| 適應視窗 / 放大 / 縮小 / 100% | `Ctrl+Shift+F` / `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| 刪除節點 / 刪除但保留子節點 | `Delete` / `Shift+Delete` |

> macOS 上以 `Cmd` 代替 `Ctrl`；完整快捷鍵可在應用程式內按 `F1` 或開啟命令面板查看與自訂。

## 💻 命令列匯出

```bash
freemind-rs --export svg  assets/demo.mm demo.svg
freemind-rs --export pdf  assets/demo.mm demo.pdf --notes-appendix
freemind-rs --export png  assets/demo.mm demo.png --scale 2 --transparent
freemind-rs --export html assets/demo.mm demo.html
```

支援 `svg` / `pdf` / `png` / `jpeg` / `html` / `md` / `opml`，無需開啟視窗即可批次匯出；完整參數見 `freemind-rs --help`。

## 🛠️ 建置與測試

需要 Rust 1.80+。

```bash
git clone https://github.com/jjoji9600-lang/freemind-rs.git
cd freemind-rs

cargo run --release -- assets/demo.mm   # 執行應用程式
cargo test                              # 500+ 自動化測試
cargo build --release                   # 產出 target/release/freemind-rs(.exe)
```

- CI 涵蓋 Windows / Linux / macOS：格式檢查、Clippy、功能檢查與測試。
- Release 工作流程自動建置 Windows 免安裝版／安裝程式、Linux、macOS Apple Silicon 與 Android debug APK，並產生 `SHA256SUMS`。
- PDF 匯出內嵌 Noto Sans SC 字型，採用 SIL Open Font License 1.1（見 [OFL-NotoSansSC.txt](assets/fonts/OFL-NotoSansSC.txt)）；Android 實驗性專案位於 `android/`。

## 📚 文件

- 🤖 AI CLI Skill (English): [skills/freemind-rs-cli/SKILL.md](skills/freemind-rs-cli/SKILL.md)
- [完整舊版手冊（簡體中文歸檔）](README_FULL_ZH.md) · [Full archived manual (English)](README_FULL_EN.md)
- [更新記錄](freemind-rs-plan/CHANGELOG.md) · [相容性矩陣](freemind-rs-plan/COMPATIBILITY.md) · [測試計畫](freemind-rs-plan/TEST_PLAN.md)
- [發布記錄](RELEASES.md) · [RELEASES_EN](RELEASES_EN.md) · [TODO / 路線圖](freemind-rs-TODO.md)

## 📄 授權

- 本專案程式碼與自繪圖示採用 [MIT License](LICENSE)。
- PDF 匯出內嵌的 Noto Sans SC 字型採用 [SIL Open Font License 1.1](assets/fonts/OFL-NotoSansSC.txt)。
- FreeMind 是獨立專案；本專案與 FreeMind 官方無關，`.mm` 為其公開檔案格式，本專案獨立實作相容讀寫。

<div align="center">
  <p><strong>如果 freemind-rs 對你有幫助，歡迎給我們一個 Star ⭐ 或提交 Issue / PR</strong></p>
  <p><a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest">下載最新版本</a> · <a href="README.md">简体中文</a></p>
</div>
