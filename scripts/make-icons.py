#!/usr/bin/env python3
"""Generate packaging icon files from the QuantFalcon logo.

The application logo is src/assets/brand/quantfalcon.png (also named in
nsh.json, which lets nsh draw the macOS .icns and Linux PNG icons itself).
This script derives the Windows multi-size .ico used by the resource
script embedded into the cross-compiled Windows runner.

Requires Pillow (`pip install pillow`).
"""

from __future__ import annotations

import argparse
from pathlib import Path

from PIL import Image

LOGO = Path("src/assets/brand/quantfalcon.png")
ICO = Path("packaging/windows/quantfalcon.ico")
ICO_SIZES = [(size, size) for size in (16, 20, 24, 32, 40, 48, 64, 128, 256)]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--logo", default=str(LOGO), help=f"source PNG (default: {LOGO})")
    parser.add_argument("--out", default=str(ICO), help=f"output .ico (default: {ICO})")
    args = parser.parse_args()

    source = Path(args.logo)
    image = Image.open(source)
    image.load()
    if image.mode != "RGBA":
        image = image.convert("RGBA")
    # Center-crop to a square so scaling never distorts the artwork.
    width, height = image.size
    side = min(width, height)
    if width != height:
        left = (width - side) // 2
        top = (height - side) // 2
        image = image.crop((left, top, left + side, top + side))
    if image.width != 1024:
        image = image.resize((1024, 1024), Image.Resampling.LANCZOS)

    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    image.save(out, format="ICO", sizes=ICO_SIZES)
    print(f"make-icons: wrote {out} ({', '.join(f'{w}x{h}' for w, h in ICO_SIZES)})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
