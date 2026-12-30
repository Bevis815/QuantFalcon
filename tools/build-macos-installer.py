#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Builds a self-contained macOS .dmg installer for QuantFalcon.

The .dmg ships QuantFalcon.app together with the local QuantFalcon data
directory (configuration, saved login files, code tables, history, ...),
placed at QuantFalcon.app/Contents/MacOS/data. The native core resolves its
data home from that folder, so a fresh Mac gets live login and local history
without setup.

Must run on a macOS host with `nsh`, `codesign` and `hdiutil` available.

Usage:
    python3 tools/build-macos-installer.py --data-source PATH
        [--out-dir .nsh/installer-build-macos] [--dist-dir dist]
"""

import argparse
import hashlib
import json
import os
import platform
import plistlib
import shutil
import subprocess
import sys
from pathlib import Path

APP = "QuantFalcon"

ROOT_FILES = (
    "wenhua.ini",
    "NewsServer.ini",
    "Option.ini",
    "TASServer.ini",
    "DeltaMethod.ini",
    "config.ini",
    "PassWord.ini",
    "LoginType.ini",
    "newsclass.ini",
    "newslink.json",
    "ADNewsClass.json",
    "GlobalCom.dll",
    "mytrader_whsp.exe",
)
DATA_DIRS = ("page", "sys", "WHData", "Data")


def require_tool(name: str, env: str = "") -> str:
    if env and os.environ.get(env):
        return os.environ[env]
    found = shutil.which(name)
    if not found:
        raise SystemExit(f"{name} not found in PATH.")
    return found


def sha256_of(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def stage_data(data_source: Path, data_dir: Path) -> None:
    if data_dir.exists():
        shutil.rmtree(data_dir)
    data_dir.mkdir(parents=True)

    for name in ROOT_FILES:
        src = data_source / name
        if not src.is_file():
            raise SystemExit(f"Missing required data file: {src}")
        shutil.copy2(src, data_dir / name)

    for src in data_source.glob("*.dat"):
        if src.is_file():
            shutil.copy2(src, data_dir / src.name)

    sync_source = data_source / "syncfile"
    if sync_source.is_dir():
        sync_dir = data_dir / "syncfile"
        sync_dir.mkdir()
        for src in sync_source.glob("*Weight.dat"):
            if src.is_file():
                shutil.copy2(src, sync_dir / src.name)

    for name in DATA_DIRS:
        src = data_source / name
        if not src.is_dir():
            raise SystemExit(f"Missing required data directory: {src}")
        shutil.copytree(src, data_dir / name)


def resolve_data_source(raw: str) -> Path:
    if not raw:
        raise SystemExit(
            "Local QuantFalcon data directory not set. "
            "Pass --data-source <dir> or set QUANTFALCON_DATA_SOURCE "
            "(a copy of the QuantFalcon data directory from the Windows machine)."
        )
    path = Path(raw).expanduser()
    if not path.is_dir():
        raise SystemExit(f"QuantFalcon data directory not found: {path}")
    return path.resolve()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument(
        "--data-source",
        default=os.environ.get("QUANTFALCON_DATA_SOURCE", ""),
        help="local QuantFalcon data directory (default: $QUANTFALCON_DATA_SOURCE)",
    )
    parser.add_argument("--out-dir", default=r".nsh/installer-build-macos", help="nsh package / staging directory")
    parser.add_argument("--dist-dir", default="dist", help="directory that receives the .dmg")
    args = parser.parse_args()

    if sys.platform != "darwin":
        raise SystemExit(f"installer-macos requires a macOS host (this host is {sys.platform}).")

    root = Path(__file__).resolve().parent.parent
    os.chdir(root)

    data_source = resolve_data_source(args.data_source)
    nsh = require_tool("nsh", "NSH")
    codesign = require_tool("codesign")
    hdiutil = require_tool("hdiutil")

    version = "0.0.0"
    try:
        version = str(json.loads((root / "nsh.json").read_text(encoding="utf-8")).get("version", version))
    except (OSError, ValueError):
        pass
    arch = platform.machine() or "arm64"

    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    dist_dir = Path(args.dist_dir)

    print(f"[1/5] nsh package -> {out_dir}", flush=True)
    result = subprocess.run([nsh, "package", "--target", "macos", "--out", str(out_dir)])
    if result.returncode != 0:
        raise SystemExit(f"nsh package failed ({result.returncode})")

    app_dir = out_dir / f"{APP}.app"
    if not app_dir.is_dir():
        raise SystemExit(f"Packaged app not found: {app_dir}")
    plist_path = app_dir / "Contents" / "Info.plist"
    try:
        with plist_path.open("rb") as handle:
            executable = plistlib.load(handle).get("CFBundleExecutable", APP)
    except (OSError, ValueError):
        executable = APP
    exe_path = app_dir / "Contents" / "MacOS" / executable
    if not exe_path.is_file():
        raise SystemExit(f"Packaged executable not found: {exe_path}")

    print(f"[2/5] Stage data from {data_source} -> {exe_path.parent / 'data'}", flush=True)
    stage_data(data_source, exe_path.parent / "data")

    print(f"[3/5] Ad-hoc sign {app_dir}", flush=True)
    result = subprocess.run([codesign, "--force", "--deep", "--sign", "-", str(app_dir)])
    if result.returncode != 0:
        raise SystemExit(f"codesign failed ({result.returncode})")

    dmg_name = f"{APP}-{version}-macos-{arch}.dmg"
    dmg_path = dist_dir / dmg_name
    print(f"[4/5] Create {dmg_path}", flush=True)
    dist_dir.mkdir(parents=True, exist_ok=True)
    if dmg_path.exists():
        dmg_path.unlink()
    result = subprocess.run(
        [hdiutil, "create", "-volname", APP, "-srcfolder", str(app_dir), "-ov", "-format", "UDZO", str(dmg_path)]
    )
    if result.returncode != 0:
        raise SystemExit(f"hdiutil failed ({result.returncode})")

    size_mb = dmg_path.stat().st_size / (1024 * 1024)
    print(f"[5/5] Done: {dmg_path} ({size_mb:.1f} MB, SHA256 {sha256_of(dmg_path).upper()})", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
