<div align="center">
  <img src="assets/app-icon.png" width="112" height="112" alt="freemind-rs ऐप आइकन">
  <h1>freemind-rs</h1>
  <p><strong>Rust में बना हल्का माइंड-मैपिंग टूल · FreeMind <code>.mm</code> के साथ नेटिव संगतता · लोकल और ऑफ़लाइन · MIT ओपन सोर्स</strong></p>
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
    <strong>हिन्दी</strong> ·
    <a href="README_pt.md">Português</a>
  </p>
  <p>
    <a href="https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml"><img src="https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
    <a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest"><img src="https://img.shields.io/github/v/release/jjoji9600-lang/freemind-rs?color=1a73e8" alt="Release"></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-green.svg" alt="MIT License"></a>
    <img src="https://img.shields.io/badge/Rust-1.80%2B-orange?logo=rust&logoColor=white" alt="Rust 1.80+">
    <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20%7C%20macOS%20%7C%20Android-6b7280" alt="समर्थित प्लेटफ़ॉर्म">
  </p>
  <img src="assets/screenshot.png" alt="freemind-rs मुख्य विंडो">
</div>

## ✨ freemind-rs क्यों चुनें

| खासियत | आपको क्या मिलता है |
| :--- | :--- |
| ⚡ **नेटिव और हल्का** | Rust + egui से बना एक ही नेटिव एक्ज़ीक्यूटेबल; Electron, Java, Node.js या WebView की ज़रूरत नहीं। तेज़ शुरुआत, कम आकार और कम संसाधन उपयोग। |
| 🧩 **FreeMind संगत** | FreeMind 0.8 / 0.9 / 1.0+ और Freeplane की `.mm` फ़ाइलें सीधे पढ़ता और लिखता है। UTF-8 / GBK अपने-आप पहचानता है और रंग, आइकन, नोट्स, रिच टेक्स्ट, विशेषताएँ, तीर, क्लोन, क्लाउड तथा अज्ञात XML सुरक्षित रखता है। |
| 🎨 **चीनी भाषा के लिए भी बेहतर** | सिस्टम फ़ॉन्ट से साफ़ रेंडरिंग, GBK पहचान, पिनयिन/पहले अक्षर से खोज और सरल–पारंपरिक चीनी सामान्यीकरण। ऐप UI सरल चीनी और अंग्रेज़ी में है; README 11 भाषाओं में उपलब्ध है। |
| 🖼️ **रिच टेक्स्ट और छवियाँ** | हर नोड में फ़ॉन्ट, रंग, बोल्ड/इटैलिक/अंडरलाइन, सूचियाँ, टेबल और छवियाँ। क्लिपबोर्ड से स्क्रीनशॉट या इमेज फ़ाइलें सीधे पेस्ट करें; वे मैप के पास `images/` में सहेजी जाती हैं। |
| 🔒 **लोकल-फ़र्स्ट और सुरक्षित** | पूरी तरह ऑफ़लाइन, कोई अकाउंट नहीं, कोई टेलीमेट्री नहीं। एटॉमिक राइट, बाहरी बदलाव में टकराव की पहचान, ड्राफ़्ट रिकवरी, वर्ज़न इतिहास, रीड-ओनली मोड और सिंगल-इंस्टेंस एडिट लॉक। |
| 📦 **संपूर्ण वर्कफ़्लो** | टैब, स्प्लिट व्यू, फ़ोकस मोड, समर्पित आउटलाइन एडिटिंग, स्तर-वार फ़ोल्डिंग, शर्तों वाले फ़िल्टर, खोजें और बदलें, कमांड पैलेट, प्रिंट प्रीव्यू और व्यापक आयात/निर्यात। |

## 🖼️ गैलरी

| रिच टेक्स्ट और छवियाँ | आइकन पिकर |
| :---: | :---: |
| ![रिच टेक्स्ट और छवियाँ](assets/rich.png) | ![आइकन पिकर](assets/icon-picker.png) |
| **रिच-टेक्स्ट एडिटर** | **एक स्तर छोटा / बड़ा करें** |
| ![रिच-टेक्स्ट एडिटर](assets/rich-editor.png) | ![स्तर-वार फ़ोल्डिंग बटन](assets/fold-level-buttons.png) |

## ⬇️ डाउनलोड

नवीनतम संस्करण **[Releases](https://github.com/jjoji9600-lang/freemind-rs/releases/latest)** से प्राप्त करें। GitHub Actions हर रिलीज़ के लिए सभी प्लेटफ़ॉर्म अपने-आप बनाता है:

| प्लेटफ़ॉर्म | फ़ाइल | नोट्स |
| :--- | :--- | :--- |
| Windows x64 | `freemind-rs-windows-x86_64.zip` | पोर्टेबल; अनज़िप करके चलाएँ |
| Windows x64 | `freemind-rs-*-windows-x86_64-setup.exe` | वैकल्पिक प्रति-उपयोगकर्ता इंस्टॉलर, एडमिन अधिकार नहीं चाहिए |
| Linux x64 | `freemind-rs-linux-x86_64.tar.gz` | पोर्टेबल |
| macOS Apple Silicon | `freemind-rs-macos-arm64.zip` | पोर्टेबल |
| Android | `freemind-rs-*-android-debug.apk` | प्रयोगात्मक, debug-साइन किया गया |
| चेकसम | `SHA256SUMS` | सभी फ़ाइलों के SHA-256 हैश |

> Windows एक्ज़ीक्यूटेबल और इंस्टॉलर हस्ताक्षरित नहीं हैं (SmartScreen चेतावनी दे सकता है)। macOS संस्करण एक अहस्ताक्षरित सिंगल बाइनरी है (पहली बार खोलने पर Gatekeeper रोक सकता है)। Android APK debug-साइन है। Releases से डाउनलोड करें और `SHA256SUMS` से सत्यापित करें।

## 🚀 30 सेकंड में शुरुआत

1. **सीधे टाइप करना शुरू करें**: प्लेसहोल्डर रूट नोड “केंद्रीय विषय” पूरी तरह आपके विषय से बदल जाता है।
2. `Tab` से चाइल्ड नोड, `Enter` से सिबलिंग नोड, `Shift+Enter` से ऊपर सिबलिंग जुड़ता है। एडिट करते समय `Tab` दबाने पर टेक्स्ट सेव होकर सीधे नया चाइल्ड बनता है।
3. नोड खींचें: लक्ष्य के ऊपर/नीचे किनारे पर छोड़ने से सिबलिंग, बीच में छोड़ने से चाइल्ड, और रूट के बाएँ/दाएँ छोड़ने से शाखा की दिशा बदलती है। `Ctrl` दबाकर खींचने पर कॉपी होता है। कैनवास के किनारे के पास खींचने पर व्यू अपने-आप खिसकता है।
4. नोड या खाली कैनवास पर राइट-क्लिक करके पूरा मेनू खोलें; नोड चुनने पर नीचे तेज़ टूलबार दिखता है।
5. `Ctrl+F` से खोजें, `Ctrl+Shift+P` से कमांड पैलेट खोलें, `F1` से सभी शॉर्टकट देखें।

## 🧰 मुख्य सुविधाएँ

### संपादन और सामग्री

- **कैनवास और आउटलाइन दोनों सिंक**: बाएँ आउटलाइन पैनल और समर्पित आउटलाइन एडिटर; मल्टी-सेलेक्ट, मार्की सेलेक्शन, रंग/आइकन/क्लाउड/हटाना बैच में।
- **रिच-टेक्स्ट नोड और नोट्स**: फ़ॉन्ट, टेक्स्ट रंग, बोल्ड/इटैलिक, अंडरलाइन, स्ट्राइकथ्रू, लिंक, सूचियाँ, टेबल और छवियाँ; नीचे स्थायी रिच-टेक्स्ट नोट्स पैनल।
- **छवियाँ**: क्लिपबोर्ड स्क्रीनशॉट या PNG / JPEG / GIF / WebP / BMP फ़ाइलें सीधे पेस्ट करें; वे मैप के साथ `images/` में अपने-आप सहेजी जाती हैं।
- **खोज, बदलें और फ़िल्टर**: शीर्षक/नोट्स, पूरा मैप/वर्तमान शाखा, रेगेक्स और केस-सेंसिटिव; आइकन, रंग, समय और विशेषताओं के AND / OR फ़िल्टर।
- **अनडू / रीडू**: बारीक इतिहास; जटिल काम भी एक ही चरण में वापस।

### दृश्य और उत्पादकता

- **टैब + स्प्लिट व्यू**: टैब खींचकर क्रम बदलें, पिन करें, मध्य-क्लिक से बंद करें; साथ-साथ तुलना करें और मैप के बीच नोड खींचकर कॉपी करें।
- **फ़ोकस मोड**: किसी भी नोड को अस्थायी रूट बनाकर देखें; ब्रेडक्रंब नेविगेशन; `Esc` से बाहर निकलें।
- **स्तर-वार फ़ोल्डिंग**: एक स्तर छोटा/बड़ा करें, स्तर 1–4 तक खोलें, केवल वर्तमान पथ दिखाएँ, पहले की स्थिति बहाल करें।
- **मिनीमैप, डॉट ग्रिड और थीम**: हल्की/गहरी UI, कई मैप थीम और कस्टम रंग।
- **सहज इंटरैक्शन**: व्हील से स्मूद ज़ूम, खींचते समय किनारे पर ऑटो-पैन, होवर पर तेज़ ऐड, शुरुआती गाइड, सेव/एक्सपोर्ट टोस्ट और विंडो की स्थिति व आकार याद।

### फ़ाइलें, निर्यात और सुरक्षा

- **फ़ाइलें**: `.mm` बिना नुकसान सेव; अज्ञात XML विशेषताएँ और एलिमेंट जैसे हैं वैसे सुरक्षित रहते हैं, और जो पूरी तरह सुरक्षित नहीं हो सकता उसकी पुष्टि सेव से पहले ली जाती है।
- **आयात**: `.mm`, OPML, Markdown, JSON, CSV, इंडेंटेड TXT, संरचित HTML, फ़ोल्डर ट्री और XMind।
- **निर्यात**: SVG, PDF, PNG, JPEG, ऑफ़लाइन सिंगल-फ़ाइल HTML, Markdown और OPML; कमांड लाइन से बैच निर्यात `--export`।
- **प्रिंट**: प्रिंट प्रीव्यू, A4 / A3, मार्जिन, ज़ूम, पेजिंग; सिस्टम प्रिंटर या फ़ाइल में प्रिंट।
- **डेटा सुरक्षा**: एटॉमिक राइट, बाहरी बदलाव और कई इंस्टेंस के टकराव की पहचान, अनसेव्ड ड्राफ़्ट रिकवरी, वर्ज़न इतिहास और बहाली; पूरी तरह ऑफ़लाइन, कोई टेलीमेट्री नहीं।

## 🧩 FreeMind संगतता

- FreeMind 0.8 / 0.9 / 1.0+ और Freeplane की `.mm` फ़ाइलें पढ़ता और लिखता है; मानक UTF-8 `.mm` सहेजता है जिसे FreeMind / Freeplane सीधे खोल सकते हैं।
- नोड टेक्स्ट, फ़ोल्डिंग, बाएँ/दाएँ स्थान, रंग और पृष्ठभूमि, लिंक, शैलियाँ, फ़ॉन्ट, आइकन, क्लाउड, किनारे, रिच-टेक्स्ट शीर्षक व नोट्स, विशेषताएँ और तीर समर्थित हैं; साथ ही `attribute_registry` / `attribute_layout`, `patterns.xml`, `.mmfilter` और क्लोन नोड भी।
- UTF-8 (BOM सहित) और GB18030 / GBK एन्कोडिंग अपने-आप पहचानता है।
- पूरी फ़ील्ड सूची और ज्ञात सीमाएँ [संगतता नोट्स](freemind-rs-plan/COMPATIBILITY.md) (चीनी) में देखें।

## ⌨️ आम शॉर्टकट

| कार्रवाई | शॉर्टकट |
| :--- | :--- |
| नया / खोलें / सेव / इस रूप में सेव करें | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| चाइल्ड / सिबलिंग / ऊपर सिबलिंग जोड़ें | `Tab` (या `Insert`) / `Enter` / `Shift+Enter` |
| नोड संपादित करें / पुष्टि / नई पंक्ति / रद्द | `F2` या डबल-क्लिक / `Enter` / `Shift+Enter` / `Esc` |
| खोजें / खोजें और बदलें / कमांड पैलेट / मदद | `Ctrl+F` / `Ctrl+H` / `Ctrl+Shift+P` / `F1` |
| कॉपी / कट / पेस्ट / शाखा की तेज़ प्रतिलिपि | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` / `Ctrl+D` |
| अनडू / रीडू | `Ctrl+Z` / `Ctrl+Y` |
| स्तर ऊपर / नीचे | `Alt+←` / `Alt+→` |
| सिबलिंग ऊपर / नीचे ले जाएँ | `Alt+↑` / `Alt+↓` |
| वर्तमान नोड फ़ोल्ड / अनफ़ोल्ड करें | `Space` |
| विंडो में फ़िट / ज़ूम इन / आउट / 100% | `Ctrl+Shift+F` / `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| नोड हटाएँ / चिल्ड्रन रखते हुए हटाएँ | `Delete` / `Shift+Delete` |

> macOS पर `Ctrl` की जगह `Cmd` इस्तेमाल करें। पूरी सूची और कस्टमाइज़ेशन ऐप में `F1` या कमांड पैलेट से देखें।

## 💻 कमांड-लाइन निर्यात

```bash
freemind-rs --export svg  assets/demo.mm demo.svg
freemind-rs --export pdf  assets/demo.mm demo.pdf --notes-appendix
freemind-rs --export png  assets/demo.mm demo.png --scale 2 --transparent
freemind-rs --export html assets/demo.mm demo.html
```

`svg` / `pdf` / `png` / `jpeg` / `html` / `md` / `opml` बिना विंडो खोले काम करते हैं। सभी विकल्प `freemind-rs --help` में देखें।

## 🛠️ बिल्ड और परीक्षण

Rust 1.80+ आवश्यक है।

```bash
git clone https://github.com/jjoji9600-lang/freemind-rs.git
cd freemind-rs

cargo run --release -- assets/demo.mm   # ऐप चलाएँ
cargo test                              # 500+ स्वचालित परीक्षण
cargo build --release                   # target/release/freemind-rs(.exe) बनाएँ
```

- CI Windows / Linux / macOS पर चलता है: फ़ॉर्मेट जाँच, Clippy, फ़ीचर जाँच और परीक्षण।
- Release वर्कफ़्लो Windows पोर्टेबल ज़िप/इंस्टॉलर, Linux, macOS Apple Silicon और Android debug APK के साथ `SHA256SUMS` अपने-आप बनाता है।
- PDF निर्यात में Noto Sans SC शामिल होता है (SIL Open Font License 1.1; [OFL-NotoSansSC.txt](assets/fonts/OFL-NotoSansSC.txt) देखें)। प्रयोगात्मक Android प्रोजेक्ट `android/` में है।

## 📚 दस्तावेज़

- 🤖 AI CLI Skill (English): [skills/freemind-rs-cli/SKILL.md](skills/freemind-rs-cli/SKILL.md)
- [पुराना पूरा मैनुअल (चीनी, आर्काइव)](README_FULL_ZH.md) · [Full archived manual (English)](README_FULL_EN.md)
- [चेंजलॉग](freemind-rs-plan/CHANGELOG.md) · [संगतता मैट्रिक्स](freemind-rs-plan/COMPATIBILITY.md) · [परीक्षण योजना](freemind-rs-plan/TEST_PLAN.md)
- [रिलीज़ रिकॉर्ड](RELEASES.md) · [RELEASES_EN](RELEASES_EN.md) · [TODO / रोडमैप](freemind-rs-TODO.md)

## 📄 लाइसेंस

- प्रोजेक्ट कोड और स्वयं बनाए गए आइकन: [MIT License](LICENSE)।
- PDF निर्यात में शामिल Noto Sans SC: [SIL Open Font License 1.1](assets/fonts/OFL-NotoSansSC.txt)।
- FreeMind एक स्वतंत्र प्रोजेक्ट है। यह प्रोजेक्ट FreeMind से संबद्ध नहीं है; `.mm` उसका सार्वजनिक फ़ाइल फ़ॉर्मेट है और संगतता स्वतंत्र रूप से लागू की गई है।

<div align="center">
  <p><strong>अगर freemind-rs आपके काम आता है, तो कृपया Star ⭐ दें या Issue / PR खोलें</strong></p>
  <p><a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest">नवीनतम संस्करण डाउनलोड करें</a> · <a href="README.md">简体中文</a></p>
</div>
