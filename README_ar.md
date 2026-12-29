<div align="center" dir="rtl">
  <img src="assets/app-icon.png" width="112" height="112" alt="أيقونة تطبيق freemind-rs">
  <h1>freemind-rs</h1>
  <p><strong>أداة خفيفة لرسم الخرائط الذهنية مكتوبة بلغة Rust · توافق أصلي مع ملفات FreeMind <code>.mm</code> · محلية وتعمل دون اتصال · مفتوحة المصدر برخصة MIT</strong></p>
  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README_EN.md">English</a> ·
    <a href="README_ja.md">日本語</a> ·
    <a href="README_ko.md">한국어</a> ·
    <a href="README_zh-TW.md">繁體中文</a> ·
    <a href="README_es.md">Español</a> ·
    <strong>العربية</strong> ·
    <a href="README_fr.md">Français</a> ·
    <a href="README_ru.md">Русский</a> ·
    <a href="README_hi.md">हिन्दी</a> ·
    <a href="README_pt.md">Português</a>
  </p>
  <p>
    <a href="https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml"><img src="https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
    <a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest"><img src="https://img.shields.io/github/v/release/jjoji9600-lang/freemind-rs?color=1a73e8" alt="الإصدار"></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-green.svg" alt="MIT License"></a>
    <img src="https://img.shields.io/badge/Rust-1.80%2B-orange?logo=rust&logoColor=white" alt="Rust 1.80+">
    <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20%7C%20macOS%20%7C%20Android-6b7280" alt="المنصات المدعومة">
  </p>
  <img src="assets/screenshot.png" alt="النافذة الرئيسية لـ freemind-rs">
</div>

## 🤖 اجعل الذكاء الاصطناعي يصمم خريطتك الذهنية

**انسخ المطالبة التالية إلى مساعد الذكاء الاصطناعي ليقوم بتصميم خريطة ذهنية لك:**

```text
أنت خبير في تصميم الخرائط الذهنية. اقرأ أولاً والتزم بدقة بمهارة skills/freemind-rs-cli/SKILL.md (https://github.com/jjoji9600-lang/freemind-rs/blob/main/skills/freemind-rs-cli/SKILL.md).

صمّم خريطة ذهنية واضحة ومنظمة للموضوع أو المادة التي سأقدمها لك، وأنشئ ملف .mm يمكن لـ FreeMind / freemind-rs فتحه:
1. استخرج 4–7 فروع رئيسية حول الموضوع المركزي، تحتوي كل منها على 2–5 نقاط فرعية ملموسة؛ استخدم كلمات مفتاحية قصيرة بدلاً من الفقرات الطويلة، واجعل العمق في حدود 4 مستويات كحد أقصى.
2. نظّم المحتوى منطقياً (ما / لماذا / كيف / المخاطر والخطوات التالية)، وميّز النقاط المهمة بألوان العقد أو الملاحظات عند الحاجة.
3. احفظ الخريطة في ملف .mm جديد بترميز UTF-8 (لا تستبدل الملفات الموجودة أبداً)، وسمِّ الملف باسم الموضوع.
4. احصل على برنامج freemind-rs التنفيذي (اختر أي خيار متاح): استخدم أولاً نسخة freemind-rs الموجودة (في PATH أو المجلد الحالي أو جذر المستودع أو الحزمة المستخرجة)؛ وإلا ابنِه بنفسك عبر `cargo build --release --locked` (الناتج في `target/release/freemind-rs(.exe)`)، أو شغّل `python skills/freemind-rs-cli/scripts/fetch_latest_release.py` (أو نزّل يدوياً حزمة منصتك من https://github.com/jjoji9600-lang/freemind-rs/releases/latest) للحصول على أحدث إصدار. ثم صدّر معاينة SVG أو PNG (`freemind-rs --export svg|png ...`) وتأكد من أن رمز الخروج 0 وأن ملف الإخراج موجود وغير فارغ؛ وإن لم يتوفر أي خيار فأخرج محتوى XML الكامل بصيغة .mm مباشرةً.
5. اختم بملخص قصير للهيكل وأخبرني بمسارات ملف .mm وملف المعاينة الناتجين.

موضوعي هو: <اكتب الموضوع والجمهور والعمق المطلوب هنا>
```

> المهارة: [`skills/freemind-rs-cli/SKILL.md`](skills/freemind-rs-cli/SKILL.md) — تشمل أيضًا جميع خيارات التصدير عبر سطر الأوامر واختيار الفرع وأكواد الخروج والتحقق من المخرجات والتصدير دفعات.

## ✨ لماذا freemind-rs؟

| الميزة | ما تحصل عليه |
| :--- | :--- |
| ⚡ **أصلي وخفيف** | ملف تنفيذي واحد مبني بـ Rust + egui؛ بلا Electron أو Java أو Node.js أو WebView. تشغيل سريع، حجم صغير واستهلاك منخفض للموارد. |
| 🧩 **متوافق مع FreeMind** | يقرأ ويكتب ملفات `.mm` الخاصة بـ FreeMind 0.8 / 0.9 / 1.0+ وFreeplane، ويكتشف UTF-8 / GBK تلقائيًا. يحافظ على الألوان والأيقونات والملاحظات والنص المنسق والسمات والأسهم والنسخ المستنسخة والسحابات وXML غير المعروف. |
| 🎨 **مصمم أيضًا للصينية** | عرض واضح بخطوط النظام، واكتشاف GBK، والبحث بالبينيين أو الحرف الأول، وتوحيد الصينية المبسطة والتقليدية. واجهة التطبيق بالصينية المبسطة والإنجليزية، وREADME متوفر بـ 11 لغة. |
| 🖼️ **نص منسق وصور** | خطوط وألوان ونص عريض/مائل/مسطر وقوائم وجداول وصور لكل عقدة. الصق لقطات الشاشة من الحافظة أو ملفات الصور مباشرةً؛ تُحفظ في `images/` بجوار الخريطة. |
| 🔒 **محلي أولًا وآمن** | يعمل دون اتصال بالكامل، بلا حسابات ولا تتبّع. كتابة ذرية، واكتشاف تعارض التعديلات الخارجية، واستعادة المسودات، وسجل الإصدارات، ووضع القراءة فقط، وقفل نسخة واحدة. |
| 📦 **سير عمل متكامل** | علامات تبويب، وعرض مقسوم، ووضع التركيز، ومحرر مخطط تفصيلي مخصص، وطي حسب المستويات، وفلاتر شرطية، وبحث واستبدال، ولوحة أوامر، ومعاينة الطباعة، واستيراد وتصدير واسع. |

## 🖼️ معرض الواجهة

| النص المنسق والصور | منتقي الأيقونات |
| :---: | :---: |
| ![النص المنسق والصور](assets/rich.png) | ![منتقي الأيقونات](assets/icon-picker.png) |
| **محرر النص المنسق** | **الطي / الفتح بمستوى واحد** |
| ![محرر النص المنسق](assets/rich-editor.png) | ![أزرار الطي حسب المستوى](assets/fold-level-buttons.png) |

## ⬇️ التنزيل

احصل على أحدث إصدار من **[Releases](https://github.com/jjoji9600-lang/freemind-rs/releases/latest)**. يبني GitHub Actions جميع المنصات تلقائيًا مع كل إصدار:

| المنصة | الملف | ملاحظات |
| :--- | :--- | :--- |
| Windows x64 | `freemind-rs-windows-x86_64.zip` | نسخة محمولة؛ فك الضغط وشغّل |
| Windows x64 | `freemind-rs-*-windows-x86_64-setup.exe` | مثبّت اختياري للمستخدم دون صلاحيات المدير |
| Linux x64 | `freemind-rs-linux-x86_64.tar.gz` | نسخة محمولة |
| macOS Apple Silicon | `freemind-rs-macos-arm64.zip` | نسخة محمولة |
| Android | `freemind-rs-*-android-debug.apk` | تجريبي، موقّع بتوقيع debug |
| ملفات التحقق | `SHA256SUMS` | قيم SHA-256 لجميع الملفات |

> ملفات Windows التنفيذية والمثبّت غير موقّعة (قد يحذّر SmartScreen)، ونسخة macOS ملف تنفيذي غير موقّع (قد يمنعه Gatekeeper عند أول تشغيل)، وAPK أندرويد موقّع بتوقيع debug. نزّل من صفحة Releases وتحقّق عبر `SHA256SUMS`.

## 🚀 ابدأ في 30 ثانية

1. **ابدأ الكتابة مباشرةً**: تُستبدل العقدة الجذرية المؤقتة «الموضوع المركزي» بالكامل بموضوعك.
2. `Tab` يضيف عقدة فرعية، و`Enter` يضيف عقدة شقيقة، و`Shift+Enter` يدرج شقيقة بالأعلى. أثناء التحرير يمكن الضغط على `Tab` لتأكيد النص وبدء عقدة فرعية جديدة.
3. اسحب العقدة: أفلتها على الحافة العلوية أو السفلية لهدف لتصبح شقيقة، أو في الوسط لتصبح فرعية، أو على الجانب الأيسر/الأيمن للجذر لتغيير اتجاه الفرع. اضغط `Ctrl` أثناء السحب للنسخ. وعند السحب قرب حافة اللوحة يتحرك العرض تلقائيًا.
4. انقر بزر الفأرة الأيمن على عقدة أو على مساحة فارغة لفتح القائمة الكاملة؛ وعند اختيار عقدة يظهر شريط أدوات سريع في الأسفل.
5. `Ctrl+F` للبحث، و`Ctrl+Shift+P` لفتح لوحة الأوامر، و`F1` لعرض جميع الاختصارات.

## 🧰 الميزات الأساسية

### التحرير والمحتوى

- **مزامنة اللوحة والمخطط التفصيلي**: لوحة مخطط على اليسار ومحرر مخطط مخصص؛ تحديد متعدد، تحديد بإطار، تغيير اللون/الأيقونات/السحابات/الحذف دفعة واحدة.
- **عقد بنص منسق وملاحظات**: خطوط وألوان نص ونص عريض/مائل/مسطر وروابط وقوائم وجداول وصور؛ لوحة ملاحظات ثابتة في الأسفل.
- **الصور**: الصق لقطات الشاشة أو ملفات PNG / JPEG / GIF / WebP / BMP؛ تُحفظ في `images/` بجوار الخريطة.
- **البحث والاستبدال والفلاتر**: العنوان/الملاحظات، الخريطة كاملة/الفرع الحالي، التعبيرات النمطية وحساسية حالة الأحرف؛ فلاتر بالأيقونة واللون والوقت والسمات بمنطق AND / OR.
- **التراجع / الإعادة**: سجل تفصيلي؛ العمليات المعقدة تُلغى بخطوة واحدة.

### العرض والإنتاجية

- **علامات التبويب + العرض المقسوم**: إعادة ترتيب بالسحب، تثبيت، إغلاق بالنقر الأوسط؛ مقارنة الخرائط جنبًا إلى جنب ونسخ العقد بالسحب بينها.
- **وضع التركيز**: استخدم أي عقدة كجذر مؤقت، مع تنقل بالمسار و`Esc` للخروج.
- **الطي حسب المستويات**: طي/فتح مستوى واحد، الفتح حتى المستويات 1–4، إظهار المسار الحالي فقط، واستعادة الحالة السابقة.
- **الخريطة المصغرة وشبكة النقاط والسمات**: واجهة فاتحة/داكنة، عدة سمات للخريطة وألوان مخصصة.
- **تفاعلات سلسة**: تكبير سلس بعجلة الفأرة، تمرير تلقائي عند السحب قرب الحافة، إضافة سريعة عند التمرير، دليل بدء، إشعارات toast للحفظ/التصدير، وتذكّر موضع النافذة وحجمها.

### الملفات والتصدير والأمان

- **الملفات**: حفظ `.mm` دون فقدان؛ تُحفظ سمات وعناصر XML غير المعروفة كما هي، وأي شيء لا يمكن حفظه بالكامل يُطلب تأكيده قبل الحفظ.
- **الاستيراد**: `.mm` وOPML وMarkdown وJSON وCSV وTXT بمسافات بادئة وHTML منظم وشجرة مجلدات وXMind.
- **التصدير**: SVG وPDF وPNG وJPEG وHTML مستقل بملف واحد وMarkdown وOPML؛ تصدير دفعات عبر `--export` من سطر الأوامر.
- **الطباعة**: معاينة الطباعة، A4 / A3، الهوامش، التكبير، تقسيم الصفحات؛ طابعة النظام أو الطباعة إلى ملف.
- **أمان البيانات**: كتابة ذرية، اكتشاف التعديلات الخارجية وتعاونات النسخ المتعددة، استعادة المسودات وسجل الإصدارات؛ دون اتصال بالكامل وبلا تتبّع.

## 🧩 التوافق مع FreeMind

- يقرأ ويكتب `.mm` من FreeMind 0.8 / 0.9 / 1.0+ وFreeplane؛ ويحفظ `.mm` بترميز UTF-8 قياسي يمكن لـ FreeMind / Freeplane فتحه مباشرةً.
- يدعم نص العقدة، الطي، الموضع يسار/يمين، الألوان والخلفيات، الروابط، الأنماط، الخطوط، الأيقونات، السحابات، الروابط البصرية، عناوين وملاحظات النص المنسق، السمات والأسهم؛ وأيضًا `attribute_registry` / `attribute_layout` و`patterns.xml` و`.mmfilter` والعقد المستنسخة.
- يكتشف UTF-8 (مع BOM) وGB18030 / GBK تلقائيًا.
- راجع [ملاحظات التوافق](freemind-rs-plan/COMPATIBILITY.md) (بالصينية) لجدول الحقول الكامل والحدود المعروفة.

## ⌨️ الاختصارات الشائعة

| الإجراء | الاختصار |
| :--- | :--- |
| جديد / فتح / حفظ / حفظ باسم | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| إضافة فرعية / شقيقة / شقيقة بالأعلى | `Tab` (أو `Insert`) / `Enter` / `Shift+Enter` |
| تحرير العقدة / تأكيد / سطر جديد / إلغاء | `F2` أو نقر مزدوج / `Enter` / `Shift+Enter` / `Esc` |
| بحث / بحث واستبدال / لوحة الأوامر / مساعدة | `Ctrl+F` / `Ctrl+H` / `Ctrl+Shift+P` / `F1` |
| نسخ / قص / لصق / تكرار الفرع سريعًا | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` / `Ctrl+D` |
| تراجع / إعادة | `Ctrl+Z` / `Ctrl+Y` |
| ترقية / خفض المستوى | `Alt+←` / `Alt+→` |
| نقل الشقيقة لأعلى / لأسفل | `Alt+↑` / `Alt+↓` |
| طي / فتح العقدة الحالية | `Space` |
| ملاءمة النافذة / تكبير / تصغير / 100% | `Ctrl+Shift+F` / `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| حذف العقدة / حذف مع إبقاء الفرعية | `Delete` / `Shift+Delete` |

> على macOS استخدم `Cmd` بدلًا من `Ctrl`. راجع `F1` أو لوحة الأوامر للقائمة الكاملة وتخصيص الاختصارات.

## 💻 التصدير من سطر الأوامر

```bash
freemind-rs --export svg  assets/demo.mm demo.svg
freemind-rs --export pdf  assets/demo.mm demo.pdf --notes-appendix
freemind-rs --export png  assets/demo.mm demo.png --scale 2 --transparent
freemind-rs --export html assets/demo.mm demo.html
```

يدعم `svg` / `pdf` / `png` / `jpeg` / `html` / `md` / `opml` دون فتح نافذة. راجع `freemind-rs --help` لكل الخيارات.

## 🛠️ البناء والاختبار

يتطلب Rust 1.80 أو أحدث.

```bash
git clone https://github.com/jjoji9600-lang/freemind-rs.git
cd freemind-rs

cargo run --release -- assets/demo.mm   # تشغيل التطبيق
cargo test                              # أكثر من 500 اختبار آلي
cargo build --release                   # إنتاج target/release/freemind-rs(.exe)
```

- يعمل CI على Windows / Linux / macOS: فحص التنسيق وClippy وفحص الميزات والاختبارات.
- يبني Release تلقائيًا ملف ZIP المحمول/المثبّت لنظام Windows وLinux وmacOS Apple Silicon وAPK أندرويد debug مع `SHA256SUMS`.
- يتضمن تصدير PDF خط Noto Sans SC (رخصة SIL Open Font License 1.1؛ راجع [OFL-NotoSansSC.txt](assets/fonts/OFL-NotoSansSC.txt)). مشروع أندرويد التجريبي في `android/`.

## 📚 الوثائق

- 🤖 AI CLI Skill (English): [skills/freemind-rs-cli/SKILL.md](skills/freemind-rs-cli/SKILL.md)
- [الدليل القديم الكامل (بالصينية، مؤرشف)](README_FULL_ZH.md) · [Full archived manual (English)](README_FULL_EN.md)
- [سجل التغييرات](freemind-rs-plan/CHANGELOG.md) · [مصفوفة التوافق](freemind-rs-plan/COMPATIBILITY.md) · [خطة الاختبار](freemind-rs-plan/TEST_PLAN.md)
- [سجل الإصدارات](RELEASES.md) · [RELEASES_EN](RELEASES_EN.md) · [TODO / خارطة الطريق](freemind-rs-TODO.md)

## 📄 الترخيص

- شفرة المشروع والأيقونات المرسومة داخليًا: [MIT License](LICENSE).
- خط Noto Sans SC المضمّن في تصدير PDF: [SIL Open Font License 1.1](assets/fonts/OFL-NotoSansSC.txt).
- مشروع FreeMind مستقل؛ هذا المشروع غير تابع لـ FreeMind رسميًا، و`.mm` هو تنسيقه العام وتنفيذ التوافق مستقل.

<div align="center">
  <p><strong>إذا كان freemind-rs مفيدًا لك، فامنحنا Star ⭐ أو افتح Issue / PR</strong></p>
  <p><a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest">تنزيل أحدث إصدار</a> · <a href="README.md">简体中文</a></p>
</div>
