#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""T80 发布资产 SHA256SUMS 生成/校验（跨平台，无 shell 差异）。

用法：
    python packaging/generate_checksums.py dist
    python packaging/generate_checksums.py dist --check

输出文件默认位于目标目录内的 SHA256SUMS，格式与 sha256sum 兼容：
    <64 位小写十六进制>  <文件名>
每个发布资产一行，按文件名排序；生成时不会把 SHA256SUMS 自身计入。
Linux/macOS 可直接用 `sha256sum -c SHA256SUMS` 或 `shasum -a 256 -c SHA256SUMS` 复核；
Windows 可用本脚本的 --check 复核，或用 `Get-FileHash`。
"""
from __future__ import annotations

import argparse
import hashlib
import sys
from pathlib import Path

CHUNK_SIZE = 1024 * 1024


def sha256_file(path: Path) -> str:
    """分块计算文件 SHA-256，避免把大安装包整体读入内存。"""
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        while True:
            chunk = handle.read(CHUNK_SIZE)
            if not chunk:
                break
            digest.update(chunk)
    return digest.hexdigest()


def list_assets(directory: Path, output_name: str) -> list[Path]:
    """列出待计入校验和的顶层普通文件（排除输出文件自身）。"""
    return sorted(
        (
            path
            for path in directory.iterdir()
            if path.is_file() and path.name != output_name
        ),
        key=lambda path: path.name,
    )


def parse_sums(path: Path) -> dict[str, str]:
    """读取 SHA256SUMS；兼容 `hash  name` 与 `hash *name`（二进制模式标记）。"""
    entries: dict[str, str] = {}
    for line_no, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if len(line) < 67 or line[64:66] not in ("  ", " *"):
            raise RuntimeError(f"SHA256SUMS 第 {line_no} 行格式错误：{raw!r}")
        digest = line[:64].lower()
        name = line[66:]
        if len(digest) != 64 or any(ch not in "0123456789abcdef" for ch in digest):
            raise RuntimeError(f"SHA256SUMS 第 {line_no} 行哈希不是 64 位十六进制：{raw!r}")
        if name in entries:
            raise RuntimeError(f"SHA256SUMS 第 {line_no} 行重复条目：{name}")
        entries[name] = digest
    return entries


def do_generate(directory: Path, output_name: str) -> int:
    assets = list_assets(directory, output_name)
    if not assets:
        print(f"错误：{directory} 中没有可生成校验和的文件", file=sys.stderr)
        return 1
    lines = []
    for asset in assets:
        digest = sha256_file(asset)
        lines.append(f"{digest}  {asset.name}")
        print(f"{digest}  {asset.name}")
    output = directory / output_name
    # 始终使用 LF，保证 Linux/macOS 上的 sha256sum -c 兼容。
    output.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"已写入 {output}（{len(assets)} 个资产）")
    return 0


def do_check(directory: Path, output_name: str) -> int:
    sums_path = directory / output_name
    if not sums_path.is_file():
        print(f"错误：找不到校验和文件：{sums_path}", file=sys.stderr)
        return 1
    entries = parse_sums(sums_path)
    assets = list_assets(directory, output_name)
    asset_names = {asset.name for asset in assets}
    failed = False
    for name in sorted(entries):
        target = directory / name
        if not target.is_file():
            print(f"缺失：{name}", file=sys.stderr)
            failed = True
            continue
        actual = sha256_file(target)
        if actual != entries[name]:
            print(f"不匹配：{name}（期望 {entries[name]}，实际 {actual}）", file=sys.stderr)
            failed = True
        else:
            print(f"OK  {name}")
    for extra in sorted(asset_names - set(entries)):
        print(f"未列入校验和：{extra}", file=sys.stderr)
        failed = True
    if failed:
        print("校验失败", file=sys.stderr)
        return 1
    print(f"校验通过：{len(entries)} 个资产与 {sums_path.name} 一致")
    return 0


def main() -> int:
    # 避免在非 UTF-8 控制台（如 Windows 代码页或 CI 英文环境）打印中文输出时编码失败。
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description="生成或校验发布资产 SHA256SUMS")
    parser.add_argument("directory", nargs="?", default="dist", help="发布资产所在目录（默认 dist）")
    parser.add_argument("--output", default="SHA256SUMS", help="校验和文件名（默认 SHA256SUMS）")
    parser.add_argument("--check", action="store_true", help="校验已有 SHA256SUMS，而不是重新生成")
    args = parser.parse_args()

    directory = Path(args.directory).resolve()
    if not directory.is_dir():
        print(f"错误：目录不存在：{directory}", file=sys.stderr)
        return 1
    if args.check:
        return do_check(directory, args.output)
    return do_generate(directory, args.output)


if __name__ == "__main__":
    sys.exit(main())
