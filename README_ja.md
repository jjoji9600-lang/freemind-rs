<div align="center">
  <img src="assets/app-icon.png" width="112" height="112" alt="freemind-rs アプリアイコン">
  <h1>freemind-rs</h1>
  <p><strong>Rust 製の軽量マインドマップツール · FreeMind <code>.mm</code> にネイティブ対応 · ローカルオフライン · MIT オープンソース</strong></p>
  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README_EN.md">English</a> ·
    <strong>日本語</strong> ·
    <a href="README_ko.md">한국어</a> ·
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
    <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20%7C%20macOS%20%7C%20Android-6b7280" alt="対応プラットフォーム">
  </p>
  <img src="assets/screenshot.png" alt="freemind-rs メイン画面">
</div>

## 🤖 AI にマインドマップをデザインしてもらう

**次のプロンプトを AI にコピーして、マインドマップをデザインしてもらいましょう：**

```text
あなたはマインドマップのデザイン専門家です。まずスキル文書 skills/freemind-rs-cli/SKILL.md（https://github.com/jjoji9600-lang/freemind-rs/blob/main/skills/freemind-rs-cli/SKILL.md）を読み、厳密に従ってください。

私が指定するテーマまたは資料に基づき、構造が明快で要点が際立つマインドマップを設計し、FreeMind / freemind-rs で開ける .mm ファイルを作成してください：
1. 中心テーマの周りに 4〜7 個の第 1 階層の枝を作り、各枝に 2〜5 個の具体的な項目を展開します。長文を避け短いキーワードを使い、階層は原則 4 階層以内にしてください。
2. 「何か / なぜ / どうやるか / リスクと次の一手」などの論理で構成し、必要に応じてノードの色やノートで重要項目を強調してください。
3. マップは新しい UTF-8 の .mm ファイルとして保存してください（既存ファイルは上書きしない）。ファイル名はテーマに基づく名前にします。
4. freemind-rs のバイナリを入手してください（いずれかの方法）：環境に既にある freemind-rs（PATH、カレントディレクトリ、リポジトリ直下、展開したパッケージ内）を優先し、なければ `cargo build --release --locked` で自分でビルド（成果物は `target/release/freemind-rs(.exe)`）、または `python skills/freemind-rs-cli/scripts/fetch_latest_release.py` を実行（もしくは https://github.com/jjoji9600-lang/freemind-rs/releases/latest から該当プラットフォームのパッケージを手動ダウンロード）して最新リリースのバイナリを取得します。そのうえで SVG または PNG のプレビューを出力し（`freemind-rs --export svg|png ...`）、終了コードが 0 で出力ファイルが存在し空でないことを確認してください。どの方法も使えない場合は、完全な .mm XML の内容を直接出力してください。
5. 最後にマップ構造を簡潔に説明し、生成した .mm とプレビューファイルのパスを教えてください。

私のテーマ：<ここにテーマ、対象読者、希望する深さを入力してください>
```

> スキル文書：[`skills/freemind-rs-cli/SKILL.md`](skills/freemind-rs-cli/SKILL.md) —— CLI エクスポートの全オプション、ブランチ指定、終了コード、出力検証、一括エクスポートも記載しています。

## ✨ freemind-rs が選ばれる理由

| 特長 | 内容 |
| :--- | :--- |
| ⚡ **ネイティブで軽量** | Rust + egui で作られた単一のネイティブ実行ファイル。Electron・Java・Node.js・WebView は不要です。起動が速く、サイズもメモリ使用量も最小限です。 |
| 🧩 **FreeMind 互換** | FreeMind 0.8 / 0.9 / 1.0+ や Freeplane の `.mm` を直接読み書き。UTF-8 / GBK を自動判別し、色・アイコン・ノート・リッチテキスト・属性・矢印・クローン・雲・未知の XML を保持します。 |
| 🎨 **中国語に最適化** | システムフォントで中国語を美しく描画。GBK 自動判別、ピンイン・頭文字検索、簡繁正規化に対応。アプリ UI は簡体中国語と English、README は 11 言語を用意しています。 |
| 🖼️ **リッチテキストと画像** | ノードごとのフォント・文字色・太字／斜体・下線・リスト・表・画像に対応。クリップボードのスクリーンショットや一般的な画像をそのまま貼り付けられ、画像はマップ横の `images/` に保存されます。 |
| 🔒 **ローカル優先・データ安全** | 完全オフライン、アカウント不要、テレメトリなし。アトミック書き込み、外部変更の競合検出、下書き復元、バージョン履歴、読み取り専用モード、単一インスタンス用の編集ロックを備えます。 |
| 📦 **一気通貫のワークフロー** | タブ、左右分割、フォーカスモード、専用アウトライン編集、階層折りたたみ、条件フィルター、検索置換、コマンドパレット、印刷プレビュー、多彩なインポート／エクスポート。 |

## 🖼️ 画面ギャラリー

| リッチテキストと画像 | アイコンピッカー |
| :---: | :---: |
| ![リッチテキストと画像](assets/rich.png) | ![アイコンピッカー](assets/icon-picker.png) |
| **リッチテキストエディター** | **1 階層ずつ折りたたみ／展開** |
| ![リッチテキストエディター](assets/rich-editor.png) | ![階層折りたたみボタン](assets/fold-level-buttons.png) |

## ⬇️ ダウンロード

最新版は **[Releases](https://github.com/jjoji9600-lang/freemind-rs/releases/latest)** から取得してください。GitHub Actions がリリースごとに全プラットフォームのビルドを自動作成します。

| プラットフォーム | ファイル | 説明 |
| :--- | :--- | :--- |
| Windows x64 | `freemind-rs-windows-x86_64.zip` | ポータブル版。解凍してすぐ実行 |
| Windows x64 | `freemind-rs-*-windows-x86_64-setup.exe` | オプションのユーザー単位インストーラー（管理者権限不要） |
| Linux x64 | `freemind-rs-linux-x86_64.tar.gz` | ポータブル版 |
| macOS Apple Silicon | `freemind-rs-macos-arm64.zip` | ポータブル版 |
| Android | `freemind-rs-*-android-debug.apk` | 実験的版、debug 署名 |
| チェックサム | `SHA256SUMS` | 全成果物の SHA-256 ハッシュ |

> Windows の実行ファイルとインストーラーは未署名です（SmartScreen の警告が出る場合があります）。macOS は未署名の単体実行ファイルで、初回起動時に Gatekeeper にブロックされる可能性があります。Android は debug 署名です。Releases からダウンロードし、`SHA256SUMS` で検証してください。

## 🚀 30 秒で使い始める

1. 起動したら**すぐに入力**できます。プレースホルダーのルート「中心主題」は入力したテーマで丸ごと置き換わります。
2. `Tab` で子ノード、`Enter` で兄弟ノード、`Shift+Enter` で上に兄弟ノードを追加します。編集中に `Tab` を押すと確定してそのまま子ノード作成へ進みます。
3. ノードをドラッグし、対象の上端／下端にドロップすると兄弟、中央にドロップすると子ノード、ルートの左右にドロップすると枝の向きを変更できます。`Ctrl` を押しながらドラッグするとコピーになります。キャンバスの端に近づくと自動でパンします。
4. ノードまたは空白キャンバスを右クリックすると全メニューが開きます。ノードを選択すると画面下部にクイックツールバーが表示されます。
5. `Ctrl+F` で検索、`Ctrl+Shift+P` でコマンドパレット、`F1` で全ショートカットを確認できます。

## 🧰 主な機能

### 編集とコンテンツ

- **キャンバスとアウトラインの双方向同期**：左側のアウトライン表示、専用アウトライン編集。複数選択、範囲選択、色／アイコン／雲／削除の一括操作。
- **リッチテキストノードとノート**：フォント、文字色、太字／斜体、下線、取り消し線、リンク、リスト、表、画像。画面下部の常設リッチテキストノートパネル。
- **画像**：クリップボードのスクリーンショットや PNG / JPEG / GIF / WebP / BMP ファイルを直接貼り付け。マップと同じ階層の `images/` に自動保存します。
- **検索・置換・フィルター**：タイトル／ノート、マップ全体／現在の枝、正規表現、大文字小文字の区別。アイコン・色・時刻・属性を AND / OR で条件フィルター。
- **元に戻す／やり直し**：きめ細かな履歴管理。複雑な操作も 1 ステップで取り消せます。

### 表示と生産性

- **タブ + 左右分割**：タブの並べ替え、固定、中クリックで閉じる。分割表示での比較やマップ間のドラッグコピー。
- **フォーカスモード**：任意のノードを一時的なルートとして表示。パンくずナビゲーション、`Esc` で終了。
- **階層の折りたたみ**：1 階層ずつ折りたたみ／展開、1〜4 階層まで展開、現在のパスのみ表示、元の状態に復元。
- **ミニマップ・ドットグリッド・テーマ**：ライト／ダークの UI、複数のマップテーマとカスタム配色。
- **なめらかな操作**：ホイールのアニメーションズーム、ドラッグ時の自動パン、ホバーでのクイック追加、初回ガイド、保存／エクスポートのトースト通知、ウィンドウ位置の記憶。

### ファイル・エクスポート・安全性

- **ファイル**：`.mm` をロスレス保存。未知の XML 属性・要素はそのまま保持し、完全に保持できない内容は保存前に確認します。
- **インポート**：`.mm`、OPML、Markdown、JSON、CSV、インデント付き TXT、構造化 HTML、ディレクトリツリー、XMind。
- **エクスポート**：SVG、PDF、PNG、JPEG、オフライン単一 HTML、Markdown、OPML。コマンドラインの一括エクスポート `--export` にも対応。
- **印刷**：印刷プレビュー、A4 / A3、余白、拡大縮小、ページ分割。システムプリンターまたはファイル出力に対応。
- **データ安全**：アトミック書き込み、外部変更・複数インスタンスの競合検出、未保存下書きの復元、バージョン履歴の比較と復元。完全オフラインでテレメトリなし。

## 🧩 FreeMind 互換性

- FreeMind 0.8 / 0.9 / 1.0+ や Freeplane が生成した `.mm` を読み書きし、標準 UTF-8 の `.mm` として保存。FreeMind / Freeplane でそのまま開けます。
- ノードの文字、折りたたみ、左右位置、色と背景、リンク、スタイル、フォント、アイコン、雲、枝、リッチテキストのタイトルとノート、属性、矢印に対応。`attribute_registry` / `attribute_layout`、`patterns.xml`、`.mmfilter`、クローンノードにも対応します。
- UTF-8（BOM 付きを含む）と GB18030 / GBK を自動判別します。
- 詳細なフィールド一覧と既知の制限は [互換性ノート](freemind-rs-plan/COMPATIBILITY.md)（中国語）をご覧ください。

## ⌨️ よく使うショートカット

| 操作 | ショートカット |
| :--- | :--- |
| 新規 / 開く / 保存 / 名前を付けて保存 | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| 子ノード / 兄弟ノード / 上に兄弟を追加 | `Tab`（または `Insert`） / `Enter` / `Shift+Enter` |
| ノード編集 / 確定 / 改行 / キャンセル | `F2` またはダブルクリック / `Enter` / `Shift+Enter` / `Esc` |
| 検索 / 検索と置換 / コマンドパレット / ヘルプ | `Ctrl+F` / `Ctrl+H` / `Ctrl+Shift+P` / `F1` |
| コピー / 切り取り / 貼り付け / 枝を複製 | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` / `Ctrl+D` |
| 元に戻す / やり直し | `Ctrl+Z` / `Ctrl+Y` |
| 昇格 / 降格 | `Alt+←` / `Alt+→` |
| 兄弟ノードを上へ / 下へ移動 | `Alt+↑` / `Alt+↓` |
| 現在のノードを折りたたむ / 展開する | `Space` |
| ウィンドウに合わせる / 拡大 / 縮小 / 100% | `Ctrl+Shift+F` / `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| ノードを削除 / 子ノードを残して削除 | `Delete` / `Shift+Delete` |

> macOS では `Ctrl` の代わりに `Cmd` を使用します。全ショートカットはアプリ内の `F1` またはコマンドパレットで確認・カスタマイズできます。

## 💻 コマンドラインエクスポート

```bash
freemind-rs --export svg  assets/demo.mm demo.svg
freemind-rs --export pdf  assets/demo.mm demo.pdf --notes-appendix
freemind-rs --export png  assets/demo.mm demo.png --scale 2 --transparent
freemind-rs --export html assets/demo.mm demo.html
```

`svg` / `pdf` / `png` / `jpeg` / `html` / `md` / `opml` に対応し、ウィンドウを開かずに一括エクスポートできます。詳しくは `freemind-rs --help` を実行してください。

## 🛠️ ビルドとテスト

Rust 1.80 以上が必要です。

```bash
git clone https://github.com/jjoji9600-lang/freemind-rs.git
cd freemind-rs

cargo run --release -- assets/demo.mm   # アプリを起動
cargo test                              # 500 件以上の自動テスト
cargo build --release                   # target/release/freemind-rs(.exe) を生成
```

- CI は Windows / Linux / macOS でフォーマットチェック、Clippy、機能チェック、テストを実行します。
- Release ワークフローは Windows ポータブル版／インストーラー、Linux、macOS Apple Silicon、Android debug APK と `SHA256SUMS` を自動生成します。
- PDF エクスポートには Noto Sans SC を埋め込みます（SIL Open Font License 1.1、[OFL-NotoSansSC.txt](assets/fonts/OFL-NotoSansSC.txt)）。実験的な Android プロジェクトは `android/` にあります。

## 📚 ドキュメント

- 🤖 AI CLI Skill (English): [skills/freemind-rs-cli/SKILL.md](skills/freemind-rs-cli/SKILL.md)
- [旧版フルマニュアル（中国語アーカイブ）](README_FULL_ZH.md) · [Full archived manual (English)](README_FULL_EN.md)
- [変更履歴](freemind-rs-plan/CHANGELOG.md) · [互換性マトリクス](freemind-rs-plan/COMPATIBILITY.md) · [テスト計画](freemind-rs-plan/TEST_PLAN.md)
- [リリース記録](RELEASES.md) · [RELEASES_EN](RELEASES_EN.md) · [TODO / ロードマップ](freemind-rs-TODO.md)

## 📄 ライセンス

- 本プロジェクトのコードと自作アイコンは [MIT License](LICENSE) です。
- PDF エクスポートに埋め込む Noto Sans SC は [SIL Open Font License 1.1](assets/fonts/OFL-NotoSansSC.txt) です。
- FreeMind は独立したプロジェクトです。本プロジェクトは FreeMind 公式とは無関係であり、`.mm` は公開されたファイル形式として独自に互換実装しています。

<div align="center">
  <p><strong>freemind-rs が役に立ったら、ぜひ Star ⭐ や Issue / PR で応援してください</strong></p>
  <p><a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest">最新版をダウンロード</a> · <a href="README.md">简体中文</a></p>
</div>
