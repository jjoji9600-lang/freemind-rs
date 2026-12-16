#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""T80 便携包/安装目录冒烟验证（不启动 GUI）。

用法：
    python packaging/verify_package.py freemind-rs-windows-x86_64.zip
    python packaging/verify_package.py freemind-rs-linux-x86_64.tar.gz
    python packaging/verify_package.py freemind-rs-macos-arm64.zip
    python packaging/verify_package.py --dir <安装目录>

检查内容：
  1. 解压（或直接使用给定目录）到包含中文与空格的干净临时路径；
  2. 存在唯一可执行的 freemind-rs / freemind-rs.exe，以及 demo.mm、README.md、LICENSE、
     licenses/OFL-NotoSansSC.txt 且均为非空文件（demo.mm 是导图 XML，LICENSE 为 MIT，
     OFL 文件含 SIL Open Font License，README 提到 freemind-rs）；
  3. 在干净目录运行 `--help`，要求退出码 0 且输出包含 freemind-rs 与 --export；
  4. 在中文路径下运行 `--export html demo.mm <中文输出>.html`，要求退出码 0 且产物非空；
  5. 全程有超时保护，不会启动阻塞的真实 GUI 窗口。

退出码 0 表示全部通过；失败时打印标准输出/错误并保留临时目录便于排查。
"""
from __future__ import annotations

import argparse
import os
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import time
import zipfile
from pathlib import Path

# 桌面便携包必须包含的文件（与 release.yml 的打包内容一致）。
REQUIRED_FILES = ("demo.mm", "README.md", "LICENSE", "OFL-NotoSansSC.txt")
# 运行外部命令的超时（秒）：--help 应瞬时返回，导出按 HTML 大小留出余量。
HELP_TIMEOUT = 60
EXPORT_TIMEOUT = 180


def decode_output(data: bytes) -> str:
    """Windows 上中文输出可能是 UTF-8 或本地代码页（GBK），依次尝试解码。"""
    for encoding in ("utf-8", "gbk", "mbcs"):
        try:
            return data.decode(encoding)
        except (UnicodeDecodeError, LookupError):
            continue
    return data.decode("utf-8", "replace")


def validate_member_name(name: str) -> str:
    """校验压缩包内条目名，拒绝绝对路径与 .. 穿越，返回统一使用 / 的相对路径。"""
    normalized = name.replace("\\", "/")
    parts = [part for part in normalized.split("/") if part not in ("", ".")]
    if not parts:
        raise RuntimeError(f"压缩包内存在空路径条目：{name!r}")
    if normalized.startswith("/") or parts[0].endswith(":") or any(part == ".." for part in parts):
        raise RuntimeError(f"压缩包内存在不安全路径：{name!r}")
    return "/".join(parts)


def extract_zip(archive: Path, dest: Path) -> None:
    """安全解压 zip：只写普通文件，保留可执行位（macOS/Linux 便携包）。"""
    with zipfile.ZipFile(archive) as zf:
        for info in zf.infolist():
            if info.is_dir():
                continue
            relative = validate_member_name(info.filename)
            target = dest / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            with zf.open(info) as src, open(target, "wb") as out:
                shutil.copyfileobj(src, out)
            mode = (info.external_attr >> 16) & 0o777
            if mode:
                os.chmod(target, mode)


def extract_tar(archive: Path, dest: Path) -> None:
    """安全解压 tar/tar.gz：只处理普通文件与目录，跳过链接/设备节点。"""
    with tarfile.open(archive, "r:*") as tf:
        for member in tf.getmembers():
            if member.isdir():
                continue
            if not member.isfile():
                continue
            relative = validate_member_name(member.name)
            target = dest / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            source = tf.extractfile(member)
            if source is None:
                raise RuntimeError(f"无法读取压缩包条目：{member.name}")
            with source, open(target, "wb") as out:
                shutil.copyfileobj(source, out)
            if member.mode:
                os.chmod(target, member.mode & 0o777)


def extract_archive(archive: Path, dest: Path) -> None:
    """按扩展名选择解压方式。"""
    lower = archive.name.lower()
    if lower.endswith(".zip"):
        extract_zip(archive, dest)
    elif lower.endswith((".tar.gz", ".tgz")):
        extract_tar(archive, dest)
    else:
        raise RuntimeError(f"不支持的压缩包格式（仅支持 .zip / .tar.gz）：{archive.name}")


def find_single(root: Path, filename: str, *, required: bool = True) -> Path | None:
    """在目录树中查找唯一匹配文件；找不到或多个时报错。"""
    matches = sorted(path for path in root.rglob(filename) if path.is_file())
    if not matches:
        if required:
            raise RuntimeError(f"缺少必需文件：{filename}")
        return None
    if len(matches) > 1:
        listed = ", ".join(str(path.relative_to(root)) for path in matches)
        raise RuntimeError(f"找到多个 {filename}，无法确定使用哪个：{listed}")
    return matches[0]


def run_command(command: list[str], cwd: Path, timeout: int, step: str) -> subprocess.CompletedProcess:
    """运行外部命令并带超时；超时或启动失败转换为带步骤名的错误。"""
    try:
        result = subprocess.run(
            command,
            cwd=str(cwd),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=timeout,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        raise RuntimeError(f"{step} 超时（{timeout} 秒）：{command}") from exc
    except OSError as exc:
        raise RuntimeError(f"{step} 无法启动：{exc}") from exc
    return result


def main() -> int:
    # 避免在非 UTF-8 控制台（如 Windows 代码页或 CI 英文环境）打印中文输出时编码失败。
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description="T80 便携包/安装目录冒烟验证（不启动 GUI）")
    parser.add_argument("archive", nargs="?", help="待验证的便携包（.zip 或 .tar.gz）")
    parser.add_argument("--dir", dest="directory", help="改为验证已解压/已安装的目录")
    parser.add_argument(
        "--exe-name",
        default="",
        help="期望的可执行文件名；默认 Windows（或文件名含 windows）为 freemind-rs.exe，其余为 freemind-rs",
    )
    parser.add_argument("--work-root", default="", help="临时工作目录的父目录；默认系统临时目录")
    parser.add_argument("--keep", action="store_true", help="验证结束后保留临时目录")
    args = parser.parse_args()

    if bool(args.archive) == bool(args.directory):
        parser.error("必须且只能提供压缩包路径或 --dir 目录之一")

    source = Path(args.archive).resolve() if args.archive else Path(args.directory).resolve()
    if args.archive and not source.is_file():
        print(f"错误：压缩包不存在：{source}", file=sys.stderr)
        return 1
    if args.directory and not source.is_dir():
        print(f"错误：目录不存在：{source}", file=sys.stderr)
        return 1

    if args.exe_name:
        exe_name = args.exe_name
    elif os.name == "nt" or "windows" in source.name.lower():
        exe_name = "freemind-rs.exe"
    else:
        exe_name = "freemind-rs"

    # 工作目录放在包含中文和空格的路径下，验证中文路径可解压、可运行、可导出。
    if args.work_root:
        work_base = Path(args.work_root).resolve()
        work_base.mkdir(parents=True, exist_ok=True)
        work_dir = work_base / f"fm-smoke-{time.strftime('%Y%m%d-%H%M%S')}-{os.getpid()}"
    else:
        work_dir = Path(tempfile.mkdtemp(prefix="fm-smoke-"))
    extract_dir = work_dir / "中文 路径" / "解压 目录"
    output_dir = work_dir / "中文 路径" / "导出 结果"

    success = False
    try:
        extract_dir.mkdir(parents=True, exist_ok=True)
        output_dir.mkdir(parents=True, exist_ok=True)

        if args.archive:
            print(f"解压 {source.name} → {extract_dir}")
            extract_archive(source, extract_dir)
            root = extract_dir
            origin = f"压缩包 {source.name}"
        else:
            root = source
            origin = f"目录 {source}"

        exe = find_single(root, exe_name)
        assert exe is not None  # required=True 时不会返回 None
        demo = find_single(root, "demo.mm")
        assert demo is not None
        readme = find_single(root, "README.md")
        assert readme is not None
        license_file = find_single(root, "LICENSE")
        assert license_file is not None
        font_license_file = find_single(root, "OFL-NotoSansSC.txt")
        assert font_license_file is not None

        for label, path in (("demo.mm", demo), ("README.md", readme), ("LICENSE", license_file)):
            if path.stat().st_size == 0:
                raise RuntimeError(f"{label} 为空文件：{path}")
        demo_bytes = demo.read_bytes()
        if b"<map" not in demo_bytes:
            raise RuntimeError("demo.mm 不是 FreeMind 导图 XML（未找到 <map）")
        if b"MIT" not in license_file.read_bytes():
            raise RuntimeError("LICENSE 内容未包含 MIT 许可标识")
        if b"SIL Open Font License" not in font_license_file.read_bytes():
            raise RuntimeError("OFL-NotoSansSC.txt 内容未包含 SIL Open Font License 标识")
        if b"freemind-rs" not in readme.read_bytes():
            raise RuntimeError("README.md 内容未提及 freemind-rs")

        # 非 Windows 平台从 zip 解压后可能丢失可执行位，统一补上再运行。
        if os.name != "nt":
            os.chmod(
                exe,
                exe.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH,
            )

        print(f"可执行文件：{exe.relative_to(root)}（{exe.stat().st_size} 字节）")

        # 1) --help 无 GUI 冒烟：输出应包含程序名与 --export 用法。
        help_result = run_command([str(exe), "--help"], root, HELP_TIMEOUT, "--help 冒烟")
        help_stdout = help_result.stdout
        if help_result.returncode != 0:
            raise RuntimeError(
                f"--help 退出码 {help_result.returncode}；stdout={decode_output(help_stdout)!r}；"
                f"stderr={decode_output(help_result.stderr)!r}"
            )
        if b"freemind-rs" not in help_stdout or b"--export" not in help_stdout:
            raise RuntimeError(
                f"--help 输出缺少预期用法（可能未正确附着终端）；stdout={decode_output(help_stdout)!r}"
            )
        print("--help 冒烟通过（退出码 0，输出包含 freemind-rs 与 --export）")

        # 2) 从包内示例导出离线 HTML 到中文路径，验证离屏导出与中文文件名/路径。
        export_path = output_dir / "导图 导出.html"
        export_result = run_command(
            [str(exe), "--export", "html", str(demo), str(export_path)],
            root,
            EXPORT_TIMEOUT,
            "示例导出冒烟",
        )
        if export_result.returncode != 0:
            raise RuntimeError(
                f"示例导出退出码 {export_result.returncode}；"
                f"stdout={decode_output(export_result.stdout)!r}；"
                f"stderr={decode_output(export_result.stderr)!r}"
            )
        if not export_path.is_file():
            raise RuntimeError(f"示例导出未生成文件：{export_path}")
        export_size = export_path.stat().st_size
        if export_size < 500:
            raise RuntimeError(f"示例导出文件过小（{export_size} 字节）：{export_path}")
        export_head = export_path.read_bytes()[:2048].lower()
        if b"<html" not in export_head:
            raise RuntimeError("示例导出文件不是 HTML（未找到 <html）")
        print(f"示例导出冒烟通过（{export_size} 字节，中文路径：{export_path}）")

        print(f"验证通过：{origin}（{exe_name}、示例、许可证、--help、中文路径导出均正常）")
        success = True
        return 0
    except Exception as exc:  # noqa: BLE001 - 命令行入口需要把失败原因清晰输出
        print(f"验证失败：{exc}", file=sys.stderr)
        return 1
    finally:
        if args.keep or not success:
            print(f"保留临时目录：{work_dir}")
        else:
            shutil.rmtree(work_dir, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
