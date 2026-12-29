# QuantFalcon

<p align="center">
  <a href="README.md">简体中文</a> · <a href="README.en.md">English</a>
</p>

<p align="center">
  <img src="src/assets/brand/quantfalcon.png" alt="QuantFalcon" width="128" />
</p>

Windows market and trading terminal. Stack: NSH 0.10.1 + TSX + Rust nshm.

```sh
nsh check
nsh test
nsh run --target windows
```

## Features

- Main window, menus, live quotes, candlesticks, timeshare, Tick, options, and news.
- Local historical data, watchlists, drawings, indicators, formulas, and price alerts.
- Simplified Chinese and English.
- System tray on macOS, Windows and Linux: closing the window keeps QuantFalcon running in the tray; the tray icon, the Dock/taskbar icon, or a second launch restores it.
- Live trading stays disabled. Prices and fills are not filled with simulated data.

## Build and Packaging

Packaging is driven by `make`; run `make help` for the full target list.

```sh
make doctor          # check nsh, Rust, Zig, cargo-zigbuild, Python
make check           # nsh check
make test            # nsh test
make package         # package for the current host
make dist            # all packages this host can build, into dist/
```

| Target | Output |
| --- | --- |
| `make package-macos` | `dist/QuantFalcon.app` and `dist/QuantFalcon-<version>-macos-<arch>.zip` (macOS host, ad-hoc signed) |
| `make package-macos-dmg` | `dist/QuantFalcon-<version>-macos-<arch>.dmg` |
| `make package-windows` | `dist/QuantFalcon-<version>-windows-x86_64.zip` and `.exe` (Zig cross build) |
| `make package-linux` | `dist/QuantFalcon-<version>-linux-x86_64.tar.gz` (native on Linux, Zig cross build elsewhere) |
| `make package-linux-deb` | the same runner as `.deb` besides the `.tar.gz` |

How the cross-platform packaging works:

- `nsh package` produces the per-platform app directory and archives from
  `nsh.json` (name, id, version, icon `src/assets/brand/quantfalcon.png`).
- `scripts/zig-cargo` is a `CARGO` wrapper for `nsh package`: it redirects
  nsh's release-runner builds for other targets through `cargo-zigbuild`
  and places the binaries where nsh expects them.
- **Windows** is cross-built with `cargo-zigbuild --target
  x86_64-pc-windows-gnu` (`make package-windows`). The app icon (generated
  from `quantfalcon.png`), version info and application manifest are
  compiled by `zig rc` from `packaging/windows/quantfalcon.rc` and linked
  into `QuantFalcon.exe` (`make windows-res`).
- **Linux** is cross-built with `cargo-zigbuild --target
  x86_64-unknown-linux-gnu.2.39` against an Ubuntu GTK 4 sysroot fetched by
  `make linux-sysroot` into `.nsh/linux-sysroot` (see
  `scripts/linux-sysroot.py`). On a Linux host, `make package-linux` builds
  natively instead.
- **macOS** is built on a macOS host by nsh itself.

Requirements: `nsh` 0.10.1, a Rust toolchain, `cargo-zigbuild`, `zig` and
`python3`; `make icons` additionally needs Pillow. `make doctor` reports
which pieces are missing.

---

## Copyright Notice

Copyright (c) 2026 Bevis. All Rights Reserved. This notice applies only to materials that the copyright holder owns or is authorized to license.

## Source Availability

QuantFalcon is source-available software. Its source code is publicly available for viewing and reference as permitted by the GitHub platform. It is not open-source software as defined by the Open Source Initiative.

## Usage Restrictions

No general permission is granted to use, modify, copy, redistribute, sublicense, or commercially exploit the Project's copyrighted materials. Any use beyond the authorized scope requires the prior written permission of the copyright holder. These restrictions do not limit the permissions granted by the [GitHub Terms of Service](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service), including viewing and forking public repositories. Third-party contributions are not currently accepted; see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

See [LICENSE](LICENSE) for the custom restrictive terms.

## Disclaimer

See [DISCLAIMER.md](DISCLAIMER.md).

## Third-Party Notices

Third-party components remain subject to their respective licenses. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Security Policy

See [SECURITY.md](SECURITY.md) to report vulnerabilities privately.
