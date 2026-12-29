#!/usr/bin/env python3
"""Fetch an x86_64 Ubuntu sysroot with GTK4 development files.

Cross-building the NSH Linux release runner from macOS/Linux requires the
GTK 4 headers, pkg-config files and shared libraries that the Rust `gtk4`
crate links against. This script resolves those Debian packages from the
Ubuntu archive and unpacks them into a prefix directory (default
`.nsh/linux-sysroot`) so `cargo zigbuild` can link against them.

Usage:
    scripts/linux-sysroot.py [--dest DIR] [--suite noble] [--arch amd64]
                             [--mirror URL] [--force]

Only the Python standard library and `tar` (bsdtar, which reads .deb
archives) are required.
"""

from __future__ import annotations

import argparse
import gzip
import json
import os
import shutil
import subprocess
import sys
import urllib.request
from pathlib import Path

DEFAULT_MIRROR = "http://archive.ubuntu.com/ubuntu"
DEFAULT_SUITE = "noble"
DEFAULT_ARCH = "amd64"
COMPONENTS = ("main", "universe")

# Development packages whose pkg-config files and libraries the NSH Linux
# runner (gtk4, pango, pangocairo, gdk-pixbuf, cairo, graphene, glib, gio,
# gobject, harfbuzz, fontconfig, freetype) needs at link time.
ROOT_PACKAGES = (
    "libgtk-4-dev",
    "libpango1.0-dev",
    "libgdk-pixbuf-2.0-dev",
    "libcairo2-dev",
    "libgraphene-1.0-dev",
    "libglib2.0-dev",
    "libharfbuzz-dev",
    "libfontconfig-dev",
    "libfreetype-dev",
    # ureq's native-tls backend (quantfalcon-native) links OpenSSL on Linux.
    "libssl-dev",
)

# Packages whose files must not land in the sysroot: Zig brings its own
# glibc headers, start files and stubs for the target glibc version, and an
# Ubuntu libc.so linker script would point at absolute host paths.
SKIP_PACKAGES = {
    "libc6",
    "libc6-dev",
    "libc-dev-bin",
    "linux-libc-dev",
    "libcrypt-dev",
}


def log(message: str) -> None:
    print(f"linux-sysroot: {message}", flush=True)


def fetch(url: str, dest: Path) -> None:
    if dest.exists() and dest.stat().st_size > 0:
        return
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp = dest.with_suffix(dest.suffix + ".part")
    req = urllib.request.Request(url, headers={"User-Agent": "quantfalcon-sysroot/1.0"})
    with urllib.request.urlopen(req, timeout=120) as response, open(tmp, "wb") as out:
        shutil.copyfileobj(response, out)
    tmp.rename(dest)


def parse_packages(text: str, component: str) -> list[dict]:
    stanzas: list[dict] = []
    current: dict[str, str] = {}
    for line in text.splitlines():
        if not line.strip():
            if current:
                stanzas.append(current)
                current = {}
            continue
        if line.startswith((" ", "\t")):
            continue
        if ":" in line:
            key, value = line.split(":", 1)
            current[key.strip()] = value.strip()
    if current:
        stanzas.append(current)
    for stanza in stanzas:
        stanza["_component"] = component
    return stanzas


def version_key(version: str):
    # Good enough for ordering Ubuntu versions: numeric chunks compare
    # numerically, the rest lexically.
    parts = []
    for chunk in version.replace("-", ".").replace("~", ".").split("."):
        parts.append((0, int(chunk)) if chunk.isdigit() else (1, chunk))
    return parts


def load_index(dest: Path, mirror: str, suite: str, arch: str) -> tuple[dict, dict]:
    cache = dest / ".cache"
    packages: dict[str, dict] = {}
    provides: dict[str, list[str]] = {}
    for component in COMPONENTS:
        url = f"{mirror}/dists/{suite}/{component}/binary-{arch}/Packages.gz"
        target = cache / f"{suite}-{component}-Packages.gz"
        log(f"fetching index {url}")
        fetch(url, target)
        with gzip.open(target, "rt", encoding="utf-8", errors="replace") as handle:
            stanzas = parse_packages(handle.read(), component)
        for stanza in stanzas:
            name = stanza.get("Package")
            package_arch = stanza.get("Architecture", "")
            if not name or package_arch not in (arch, "all"):
                continue
            existing = packages.get(name)
            if existing is None or version_key(stanza.get("Version", "")) > version_key(
                existing.get("Version", "")
            ):
                packages[name] = stanza
            for provided in stanza.get("Provides", "").split(","):
                provided_name = provided.strip().split(" ")[0]
                if provided_name:
                    providers = provides.setdefault(provided_name, [])
                    if name not in providers:
                        providers.append(name)
    return packages, provides


def dependency_groups(value: str) -> list[list[str]]:
    groups: list[list[str]] = []
    for clause in value.split(","):
        clause = clause.strip()
        if not clause:
            continue
        options = []
        for option in clause.split("|"):
            name = option.strip().split(" ")[0].split("(")[0].strip()
            name = name.split(":")[0]
            if name:
                options.append(name)
        if options:
            groups.append(options)
    return groups


def resolve(index: dict, provides: dict, roots) -> list[str]:
    selected: set[str] = set()
    queue = list(roots)
    missing: set[str] = set()
    while queue:
        name = queue.pop()
        if name in selected:
            continue
        stanza = index.get(name)
        if stanza is None:
            candidates = provides.get(name)
            if not candidates:
                missing.add(name)
                continue
            # Prefer a provider that is a real package name; sorted for
            # reproducible output.
            stanza = index[candidates[0]]
            name = candidates[0]
            if name in selected:
                continue
        selected.add(name)
        for field in ("Pre-Depends", "Depends"):
            for group in dependency_groups(stanza.get(field, "")):
                for option in group:
                    if option in index or option in provides:
                        queue.append(option)
                        break
    if missing:
        log("warning: unresolved dependencies: " + ", ".join(sorted(missing)))
    return sorted(selected)


def ar_members(data: bytes) -> dict[str, bytes]:
    """Return the members of a Unix ar archive (.deb), keyed by name."""
    if not data.startswith(b"!<arch>\n"):
        raise ValueError("not an ar archive")
    members: dict[str, bytes] = {}
    offset = 8
    while offset + 60 <= len(data):
        header = data[offset : offset + 60]
        name = header[:16].decode("ascii", errors="replace").strip()
        if name.endswith("/"):
            name = name[:-1]
        try:
            size = int(header[48:58].decode("ascii").strip())
        except ValueError:
            break
        start = offset + 60
        members[name] = data[start : start + size]
        offset = start + size + (size % 2)
    return members


def unpack(deb: Path, dest: Path) -> None:
    members = ar_members(deb.read_bytes())
    payload_name = next(
        (name for name in members if name.startswith("data.tar")), None
    )
    if payload_name is None:
        raise SystemExit(f"linux-sysroot: {deb} has no data.tar member")
    result = subprocess.run(
        ["tar", "-xf", "-", "-C", str(dest)],
        input=members[payload_name],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    if result.returncode != 0:
        raise SystemExit(
            f"linux-sysroot: failed to unpack {payload_name} of {deb} "
            f"({result.stderr.decode(errors='replace')}); is bsdtar with zstd support installed?"
        )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--dest", default=".nsh/linux-sysroot", help="sysroot directory (default: .nsh/linux-sysroot)")
    parser.add_argument("--suite", default=DEFAULT_SUITE, help="Ubuntu suite (default: noble)")
    parser.add_argument("--arch", default=DEFAULT_ARCH, help="Debian architecture (default: amd64)")
    parser.add_argument("--mirror", default=DEFAULT_MIRROR, help="Ubuntu mirror URL")
    parser.add_argument("--force", action="store_true", help="re-extract every package")
    args = parser.parse_args()

    dest = Path(args.dest).resolve()
    marker = dest / ".complete"
    if marker.exists() and not args.force:
        log(f"sysroot already present at {dest} (use --force to rebuild)")
        return 0

    already_unpacked: set[str] = set()
    if args.force:
        for child in dest.iterdir():
            if child.name == ".cache":
                continue
            if child.is_dir():
                shutil.rmtree(child)
            else:
                child.unlink()
    elif (dest / "sysroot.json").exists():
        try:
            previous = json.loads((dest / "sysroot.json").read_text())
            already_unpacked = set(previous.get("packages", []))
        except (OSError, ValueError):
            already_unpacked = set()

    dest.mkdir(parents=True, exist_ok=True)
    index, provides = load_index(dest, args.mirror, args.suite, args.arch)
    selected = resolve(index, provides, ROOT_PACKAGES)
    log(f"resolved {len(selected)} packages")

    pool = dest / ".cache" / "pool"
    unpacked = sorted(already_unpacked & set(selected))
    for name in selected:
        if name in SKIP_PACKAGES or name in already_unpacked:
            continue
        stanza = index[name]
        filename = stanza.get("Filename")
        if not filename:
            continue
        deb = pool / Path(filename).name
        url = f"{args.mirror}/{filename}"
        fetch(url, deb)
        unpack(deb, dest)
        unpacked.append(name)

    # A pkg-config wrapper lets the environment point pkgconf at the
    # sysroot without touching the host's .pc search path.
    pc_dirs = [
        dest / "usr" / "lib" / f"{args.arch}-linux-gnu" / "pkgconfig",
        dest / "usr" / "share" / "pkgconfig",
    ]
    lib_dir = dest / "usr" / "lib" / f"{args.arch}-linux-gnu"
    info = {
        "suite": args.suite,
        "arch": args.arch,
        "packages": unpacked,
        "pkg_config_libdir": [str(path) for path in pc_dirs],
        "lib_dir": str(lib_dir),
    }
    (dest / "sysroot.json").write_text(json.dumps(info, indent=2) + "\n")
    marker.write_text("ok\n")
    log(f"unpacked {len(unpacked)} packages into {dest}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
