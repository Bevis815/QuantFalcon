#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Builds a self-contained macOS .dmg installer for QuantFalcon.

The .dmg ships QuantFalcon.app together with an encrypted payload
(data.qfdat) of the local QuantFalcon data directory (configuration, saved
login files, code tables, history, ...) beside the executable. On first start
the native core unpacks it into a per-user folder, so a fresh Mac gets live
login and local history without setup and the app bundle holds no plain data
files.

Must run on a macOS host with `nsh`, `codesign` and `hdiutil` available.

Usage:
    python3 tools/build-macos-installer.py [--data-source PATH]
        [--out-dir .nsh/installer-build-macos] [--dist-dir dist]

The data source defaults to ext/quantfalcon-native/private/data in the repository (gitignored); pass
--data-source or set QUANTFALCON_DATA_SOURCE to use another directory.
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

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installer_payload import PAYLOAD_NAME, build_payload, check_private_login

APP = "QuantFalcon"
LOCAL_DATA_SOURCE = Path("ext") / "quantfalcon-native" / "private" / "data"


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


def resolve_data_source(raw: str, root: Path) -> Path:
    hint = raw or os.environ.get("QUANTFALCON_DATA_SOURCE", "")
    if hint:
        path = Path(hint).expanduser()
        if not path.is_dir():
            raise SystemExit(f"QuantFalcon data directory not found: {path}")
        return path.resolve()
    local = root / LOCAL_DATA_SOURCE
    if local.is_dir():
        return local.resolve()
    raise SystemExit(
        f"QuantFalcon data directory not found: expected {local}. "
        "Copy the QuantFalcon data files there, or pass --data-source / set QUANTFALCON_DATA_SOURCE."
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument(
        "--data-source",
        default="",
        help="local QuantFalcon data directory (default: ext/quantfalcon-native/private/data; or $QUANTFALCON_DATA_SOURCE)",
    )
    parser.add_argument("--out-dir", default=r".nsh/installer-build-macos", help="nsh package / staging directory")
    parser.add_argument("--dist-dir", default="dist", help="directory that receives the .dmg")
    args = parser.parse_args()

    if sys.platform != "darwin":
        raise SystemExit(f"installer-macos requires a macOS host (this host is {sys.platform}).")

    root = Path(__file__).resolve().parent.parent
    os.chdir(root)

    check_private_login(root)
    data_source = resolve_data_source(args.data_source, root)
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

    print(f"[2/5] Encrypt data payload from {data_source} -> {exe_path.parent / PAYLOAD_NAME}", flush=True)
    plain_data = exe_path.parent / "data"
    if plain_data.exists():
        shutil.rmtree(plain_data)
    file_count, plain_bytes = build_payload(data_source, exe_path.parent / PAYLOAD_NAME)
    print(f"      {file_count} files, {plain_bytes / (1024 * 1024):.1f} MB plain", flush=True)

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
