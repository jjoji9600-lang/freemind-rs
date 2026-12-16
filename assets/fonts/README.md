# PDF 导出随包字体（T57）

`NotoSansSC-Regular-gb2312.ttf.gz` 是矢量 PDF 导出使用的唯一随包字体，缺字时再按
`OS/2.fsType` 嵌入许可回退到系统 CJK 字体（见 `src/export_pdf.rs`）。

## 来源与许可

- 字体：Noto Sans SC（上游 `google/fonts` 仓库 `ofl/notosanssc/NotoSansSC[wght].ttf`，
  `https://raw.githubusercontent.com/google/fonts/main/ofl/notosanssc/NotoSansSC%5Bwght%5D.ttf`）。
- 许可：SIL Open Font License 1.1，见同目录 `OFL-NotoSansSC.txt`（原样复制自上游
  `ofl/notosanssc/OFL.txt`）。OFL 允许随软件嵌入、再分发和子集化，保留版权与许可声明即可。
- 原始可变字体 SHA-256：`A3041811A78C361B1DE50F953C805E0244951C21C5BD412F7232EF0D899AF0DA`。
- 静态化后（wght=400）完整字体约 10.6 MB，未随包提交。

## 子集策略与体积

- 用 `fontTools.varLib.instancer` 把可变字体固定到 `wght=400`，再用 `pyftsubset`
  只保留下列字符集，并丢弃 PDF 渲染不需要的布局/竖排/提示表：
  - ASCII（U+0020–007E）、Latin-1（U+00A0–00FF）；
  - 常用符号与标点区段：U+2000–206F、U+2190–21FF、U+2200–22FF、U+2460–24FF、
    U+25A0–25FF、U+2600–26FF、U+3000–303F、U+3200–33FF、U+FF00–FFEF、
    U+2E80–2FDF（CJK 部首）；
  - GB2312 全部汉字与符号（6763 个汉字 + 符号），覆盖简体中文日常输入。
- 共 9542 个码点；子集后 TTF 2,444,728 字节，gzip（level 9）后
  `NotoSansSC-Regular-gb2312.ttf.gz` 1,512,149 字节；运行时解压后交给 `subsetter`
  按当前导图实际用到的字形再次子集化，所以每份 PDF 只嵌入用到的字形。
- 子集 TTF SHA-256：`3439DDE631D3F36AFB177F1CB358274EBAA6B83712CF241D05142CED51EB55CC`；
  gzip 文件 SHA-256：`2A8619ACDC6441028221F6397FDF2321BC3BD0C84E9179BAF78E84051A1905AE`。
- 不在 GB2312 内的汉字（如大部分繁体/生僻字）在导出时按优先级尝试系统 CJK 字体
  （`src/text.rs` 的 `pdf_fallback_font_paths`：Windows 为 DengXian/SimHei/微软雅黑等，
  macOS 为 PingFang 等，Linux 为 Noto CJK/WQY/Droid 等）。只有 `OS/2.fsType` 允许嵌入
  （非 Restricted、未禁止子集化、允许轮廓嵌入）且为 TrueType 轮廓的字体才会被嵌入；
  没有可用回退字体时该字符会被跳过（不会输出方块，也不会误用许可不明/禁止嵌入的字体）。

## 复现子集

```powershell
# 在空目录执行；需要 Python + fonttools
python assets/fonts/subset_noto_sans_sc.py <临时目录>
```

脚本会下载可变字体、固定字重、按上述字符集子集化并 gzip；不修改仓库其他文件。
