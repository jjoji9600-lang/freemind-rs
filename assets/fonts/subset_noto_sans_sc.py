"""重新生成 PDF 导出随包的 Noto Sans SC 子集（T57）。

用法：python assets/fonts/subset_noto_sans_sc.py <临时目录>
需要：Python 3.10+、fonttools（pyftsubset）。脚本只读取远程字体并在临时目录
生成文件，不会自动覆盖仓库资产；确认输出后手动替换
assets/fonts/NotoSansSC-Regular-gb2312.ttf.gz 与校验和（见 README.md）。
"""

import gzip
import os
import shutil
import sys
import urllib.request

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

VF_URL = "https://raw.githubusercontent.com/google/fonts/main/ofl/notosanssc/NotoSansSC%5Bwght%5D.ttf"
OFL_URL = "https://raw.githubusercontent.com/google/fonts/main/ofl/notosanssc/OFL.txt"


def codepoints() -> set[int]:
    """ASCII + Latin-1 + 常用符号区段 + GB2312 全部字符。"""
    chars = set(range(0x20, 0x7F)) | set(range(0xA0, 0x100))
    ranges = [
        (0x2000, 0x206F),
        (0x2190, 0x21FF),
        (0x2200, 0x22FF),
        (0x2460, 0x24FF),
        (0x25A0, 0x25FF),
        (0x2600, 0x26FF),
        (0x3000, 0x303F),
        (0x3200, 0x33FF),
        (0x2E80, 0x2FDF),
        (0xFF00, 0xFFEF),
    ]
    for start, end in ranges:
        chars |= set(range(start, end + 1))
    for hi in range(0xA1, 0xF8):
        for lo in range(0xA1, 0xFF):
            try:
                text = bytes([hi, lo]).decode("gb2312")
            except UnicodeDecodeError:
                continue
            chars |= {ord(ch) for ch in text}
    return {c for c in chars if c >= 0x20}


def main() -> None:
    if len(sys.argv) != 2:
        print(__doc__)
        sys.exit(2)
    work = os.path.abspath(sys.argv[1])
    os.makedirs(work, exist_ok=True)
    vf = os.path.join(work, "NotoSansSC-VF.ttf")
    if not os.path.exists(vf):
        urllib.request.urlretrieve(VF_URL, vf)
    ofl = os.path.join(work, "OFL.txt")
    if not os.path.exists(ofl):
        urllib.request.urlretrieve(OFL_URL, ofl)

    font = TTFont(vf)
    static = instancer.instantiateVariableFont(font, {"wght": 400}, updateFontNames=True)
    full = os.path.join(work, "NotoSansSC-Regular-full.ttf")
    static.save(full)

    chars = codepoints()
    text_file = os.path.join(work, "chars-gb2312.txt")
    with open(text_file, "w", encoding="utf-8") as f:
        f.write("".join(chr(c) for c in sorted(chars)))
    out = os.path.join(work, "NotoSansSC-Regular-gb2312.ttf")
    subset.main(
        [
            full,
            "--output-file=" + out,
            "--text-file=" + text_file,
            "--layout-features=",
            "--no-hinting",
            "--name-IDs=*",
            "--name-languages=*",
            "--notdef-outline",
            "--recommended-glyphs",
            "--drop-tables+=vhea,vmtx,BASE,GDEF,GPOS,GSUB,STAT,gasp,prep",
            "--glyph-names",
        ]
    )
    with open(out, "rb") as src, gzip.open(out + ".gz", "wb", compresslevel=9) as dst:
        shutil.copyfileobj(src, dst)
    print("chars:", len(chars))
    print("ttf:", os.path.getsize(out), "gz:", os.path.getsize(out + ".gz"))


if __name__ == "__main__":
    main()
