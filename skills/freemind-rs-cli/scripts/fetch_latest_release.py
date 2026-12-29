#!/usr/bin/env python3
"""Download and extract the latest freemind-rs CLI binary from GitHub Releases.

Usage:
    python skills/freemind-rs-cli/scripts/fetch_latest_release.py [--dir DIR]

Prints the absolute path of the freemind-rs executable on success.
Only uses the official repository and verifies SHA256SUMS when present.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import stat
import sys
import tarfile
import tempfile
import urllib.error
import urllib.request
import zipfile
from pathlib import Path

REPO = "jjoji9600-lang/freemind-rs"
API_LATEST = f"https://api.github.com/repos/{REPO}/releases/latest"
USER_AGENT = "freemind-rs-cli-skill/1.0"


def fail(message: str, code: int = 1) -> "NoReturn":
    print(f"error: {message}", file=sys.stderr)
    raise SystemExit(code)


def request_bytes(url: str) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=60) as resp:
        return resp.read()


def request_json(url: str) -> dict:
    return json.loads(request_bytes(url).decode("utf-8"))


def platform_asset() -> str:
    sys_name = platform.system().lower()
    machine = platform.machine().lower()
    if sys_name == "windows":
        if machine in ("amd64", "x86_64"):
            return "freemind-rs-windows-x86_64.zip"
        fail(f"no prebuilt Windows asset for architecture: {machine}")
    if sys_name == "linux":
        if machine in ("x86_64", "amd64"):
            return "freemind-rs-linux-x86_64.tar.gz"
        fail(f"no prebuilt Linux asset for architecture: {machine}")
    if sys_name == "darwin":
        if machine in ("arm64", "aarch64"):
            return "freemind-rs-macos-arm64.zip"
        fail(f"no prebuilt macOS asset for architecture: {machine}")
    fail(f"unsupported platform: {sys_name} {machine}")
    return ""  # unreachable


def safe_extract(archive: Path, dest: Path) -> None:
    dest = dest.resolve()
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as zf:
            for info in zf.infolist():
                target = (dest / info.filename).resolve()
                if dest != target and dest not in target.parents:
                    fail(f"unsafe path in archive: {info.filename}")
                if info.is_dir():
                    target.mkdir(parents=True, exist_ok=True)
                    continue
                target.parent.mkdir(parents=True, exist_ok=True)
                with zf.open(info) as src, open(target, "wb") as dst:
                    dst.write(src.read())
                mode = (info.external_attr >> 16) & 0xFFFF
                if mode:
                    try:
                        os.chmod(target, mode)
                    except OSError:
                        pass
    elif archive.name.endswith(".tar.gz"):
        with tarfile.open(archive, "r:gz") as tf:
            for member in tf.getmembers():
                target = (dest / member.name).resolve()
                if dest != target and dest not in target.parents:
                    fail(f"unsafe path in archive: {member.name}")
            for member in tf.getmembers():
                if not member.isfile() and not member.isdir():
                    continue
                try:
                    tf.extract(member, dest, filter="data")
                except TypeError:
                    # Python < 3.11.4 does not support the filter argument;
                    # archive member paths were validated above.
                    tf.extract(member, dest)
    else:
        fail(f"unsupported archive format: {archive.name}")


def find_executable(root: Path) -> Path | None:
    names = {"freemind-rs.exe", "freemind-rs"}
    candidates = []
    for path in root.rglob("*"):
        if path.is_file() and path.name.lower() in names:
            candidates.append(path)
    if not candidates:
        return None
    candidates.sort(key=lambda p: (len(p.parts), p.name))
    return candidates[0]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--dir",
        default=os.path.join(os.getcwd(), ".freemind-rs-bin"),
        help="directory to extract the release into (default: ./.freemind-rs-bin)",
    )
    parser.add_argument(
        "--tag",
        default="latest",
        help="release tag to download, e.g. v0.6.7 (default: latest)",
    )
    args = parser.parse_args()

    api_url = API_LATEST if args.tag == "latest" else f"https://api.github.com/repos/{REPO}/releases/tags/{args.tag}"
    try:
        release = request_json(api_url)
    except urllib.error.HTTPError as exc:
        fail(f"GitHub API returned HTTP {exc.code}: {api_url}")
    except Exception as exc:  # noqa: BLE001
        fail(f"failed to query GitHub release API: {exc}")

    asset_name = platform_asset()
    assets = {a.get("name"): a for a in release.get("assets", [])}
    if asset_name not in assets:
        names = ", ".join(sorted(n for n in assets if n))
        fail(f"asset {asset_name!r} not found in release {release.get('tag_name')}. Available: {names}")

    out_dir = Path(args.dir).expanduser().resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    tag = release.get("tag_name") or args.tag

    with tempfile.TemporaryDirectory(prefix="freemind-rs-") as tmp:
        tmp_dir = Path(tmp)
        asset_path = tmp_dir / asset_name
        print(f"Downloading {asset_name} ({tag})...", file=sys.stderr)
        try:
            asset_path.write_bytes(request_bytes(assets[asset_name]["browser_download_url"]))
        except Exception as exc:  # noqa: BLE001
            fail(f"failed to download {asset_name}: {exc}")

        sums_asset = assets.get("SHA256SUMS")
        if sums_asset:
            try:
                sums_text = request_bytes(sums_asset["browser_download_url"]).decode("utf-8", errors="replace")
                expected = None
                for line in sums_text.splitlines():
                    parts = line.strip().split(None, 1)
                    if len(parts) == 2 and parts[1].strip().lstrip("*") == asset_name:
                        expected = parts[0].lower()
                        break
                if expected:
                    actual = hashlib.sha256(asset_path.read_bytes()).hexdigest()
                    if actual != expected:
                        fail(f"SHA256 mismatch for {asset_name}: expected {expected}, got {actual}")
                else:
                    print("warning: asset not listed in SHA256SUMS; skipping checksum verification", file=sys.stderr)
            except SystemExit:
                raise
            except Exception as exc:  # noqa: BLE001
                print(f"warning: could not verify SHA256SUMS: {exc}", file=sys.stderr)

        extract_dir = out_dir / tag
        extract_dir.mkdir(parents=True, exist_ok=True)
        safe_extract(asset_path, extract_dir)

    exe = find_executable(extract_dir)
    if exe is None:
        fail(f"extracted {asset_name} but could not find freemind-rs executable under {extract_dir}")
    if os.name != "nt":
        try:
            exe.chmod(exe.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
        except OSError:
            pass
    print(str(exe.resolve()))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
