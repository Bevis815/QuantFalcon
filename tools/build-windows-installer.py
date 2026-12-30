#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Builds dist/QuantFalcon-setup.exe: a self-contained Windows installer.

The installer ships the QuantFalcon app together with an encrypted payload
(data.qfdat) of the local QuantFalcon data directory (configuration, saved
login files, code tables, history, ...) beside the executable. On first start
the native core unpacks it into a per-user folder, so a fresh machine gets
live login and local history without setup and the install directory holds no
plain data files.

Usage:
    python tools/build-windows-installer.py [--data-source PATH]
        [--out-dir .nsh/installer-build] [--dist-dir dist] [--iscc PATH]

The data source defaults to ext/quantfalcon-native/private/data in the repository (gitignored); pass
--data-source or set QUANTFALCON_DATA_SOURCE to use another directory.
"""

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installer_payload import PAYLOAD_NAME, build_payload, check_private_login

APP = "QuantFalcon"
LOCAL_DATA_SOURCE = Path("ext") / "quantfalcon-native" / "private" / "data"
FALLBACK_DATA_SOURCE = Path(r"D:\wh6通用版")


def find_iscc(hint: str) -> Path:
    candidates = []
    if hint:
        candidates.append(hint)
    if os.environ.get("ISCC"):
        candidates.append(os.environ["ISCC"])
    which = shutil.which("iscc")
    if which:
        candidates.append(which)
    candidates += [
        r"D:\Inno Setup 6\ISCC.exe",
        os.path.join(os.environ.get("ProgramFiles(x86)", ""), "Inno Setup 6", "ISCC.exe"),
        os.path.join(os.environ.get("ProgramFiles", ""), "Inno Setup 6", "ISCC.exe"),
        os.path.join(os.environ.get("LOCALAPPDATA", ""), "Programs", "Inno Setup 6", "ISCC.exe"),
    ]
    for candidate in candidates:
        if candidate and Path(candidate).is_file():
            return Path(candidate).resolve()
    raise SystemExit("ISCC.exe not found. Install Inno Setup 6 or pass --iscc <path>.")


def find_nsh() -> str:
    nsh = os.environ.get("NSH") or shutil.which("nsh")
    if not nsh:
        raise SystemExit("nsh not found in PATH (set NSH to override).")
    return nsh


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
    if FALLBACK_DATA_SOURCE.is_dir():
        return FALLBACK_DATA_SOURCE.resolve()
    raise SystemExit(
        f"QuantFalcon data directory not found: expected {local}. "
        "Copy the QuantFalcon data files there, or pass --data-source / set QUANTFALCON_DATA_SOURCE."
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument(
        "--data-source",
        default="",
        help="local QuantFalcon data directory (default: ext/quantfalcon-native/private/data, then D:\\wh6通用版; or $QUANTFALCON_DATA_SOURCE)",
    )
    parser.add_argument("--out-dir", default=r".nsh\installer-build", help="nsh package / staging directory")
    parser.add_argument("--dist-dir", default="dist", help="directory that receives QuantFalcon-setup.exe")
    parser.add_argument("--iscc", default="", help="path to Inno Setup 6 ISCC.exe")
    args = parser.parse_args()

    root = Path(__file__).resolve().parent.parent
    os.chdir(root)

    check_private_login(root)
    data_source = resolve_data_source(args.data_source, root)
    iscc = find_iscc(args.iscc)
    nsh = find_nsh()

    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    dist_dir = Path(args.dist_dir)

    print(f"[1/4] nsh package -> {out_dir}", flush=True)
    result = subprocess.run([nsh, "package", "--target", "windows", "-o", str(out_dir)])
    if result.returncode != 0:
        raise SystemExit(f"nsh package failed ({result.returncode})")

    app_dir = out_dir / APP
    iss_path = out_dir / f"{APP}.iss"
    if not (app_dir / f"{APP}.exe").is_file():
        raise SystemExit(f"Packaged app not found: {app_dir / (APP + '.exe')}")
    if not iss_path.is_file():
        raise SystemExit(f"Installer script not generated: {iss_path}")

    print(f"[2/4] Encrypt data payload from {data_source} -> {app_dir / PAYLOAD_NAME}", flush=True)
    plain_data = app_dir / "data"
    if plain_data.exists():
        shutil.rmtree(plain_data)
    file_count, plain_bytes = build_payload(data_source, app_dir / PAYLOAD_NAME)
    print(f"      {file_count} files, {plain_bytes / (1024 * 1024):.1f} MB plain", flush=True)

    print(f"[3/4] Compile installer with {iscc}", flush=True)
    result = subprocess.run([str(iscc), "/Q", str(iss_path)])
    if result.returncode != 0:
        raise SystemExit(f"ISCC failed ({result.returncode})")

    setup = out_dir / "Output" / f"{APP}-setup.exe"
    if not setup.is_file():
        found = next(out_dir.rglob(f"{APP}-setup.exe"), None)
        if found is None:
            raise SystemExit(f"Installer exe not produced under {out_dir}")
        setup = found

    print(f"[4/4] Publish -> {dist_dir}", flush=True)
    dist_dir.mkdir(parents=True, exist_ok=True)
    target = dist_dir / f"{APP}-setup.exe"
    shutil.copy2(setup, target)
    size_mb = target.stat().st_size / (1024 * 1024)
    print(f"Done: {target} ({size_mb:.1f} MB, SHA256 {sha256_of(target).upper()})", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
