#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Builds dist/QuantFalcon-setup.exe: a self-contained Windows installer.

The installer ships the QuantFalcon app together with the local QuantFalcon
data directory (configuration, saved login files, code tables, history, ...),
placed at <install dir>/data. The native core resolves its data home from that
folder, so a fresh machine gets live login and local history without setup.

Usage:
    python tools/build-windows-installer.py [--data-source PATH]
        [--out-dir .nsh/installer-build] [--dist-dir dist] [--iscc PATH]
"""

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
from pathlib import Path

APP = "QuantFalcon"
DEFAULT_DATA_SOURCE = r"D:\wh6通用版"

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


def stage_data(data_source: Path, app_dir: Path) -> Path:
    data_dir = app_dir / "data"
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
    return data_dir


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument(
        "--data-source",
        default=os.environ.get("QUANTFALCON_DATA_SOURCE") or DEFAULT_DATA_SOURCE,
        help=f"local QuantFalcon data directory (default: {DEFAULT_DATA_SOURCE})",
    )
    parser.add_argument("--out-dir", default=r".nsh\installer-build", help="nsh package / staging directory")
    parser.add_argument("--dist-dir", default="dist", help="directory that receives QuantFalcon-setup.exe")
    parser.add_argument("--iscc", default="", help="path to Inno Setup 6 ISCC.exe")
    args = parser.parse_args()

    root = Path(__file__).resolve().parent.parent
    os.chdir(root)

    data_source = Path(args.data_source)
    if not data_source.is_dir():
        raise SystemExit(
            f"QuantFalcon data directory not found: {data_source} "
            "(set --data-source or QUANTFALCON_DATA_SOURCE)."
        )
    data_source = data_source.resolve()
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

    print(f"[2/4] Stage data from {data_source} -> {app_dir / 'data'}", flush=True)
    stage_data(data_source, app_dir)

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
