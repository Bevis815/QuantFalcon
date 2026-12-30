# QuantFalcon

<p align="center">
  <a href="README.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a> ·
  <a href="README.en.md">English</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.pt.md">Português</a> ·
  <a href="README.ru.md">Русский</a>
</p>

<p align="center">
  <img src="src/assets/brand/quantfalcon.png" alt="QuantFalcon" width="128" />
</p>

Cross-platform desktop market and trading terminal. The UI is TSX, the business core is Rust, and the whole app runs on the native NSH desktop framework.

```sh
nsh check
nsh test
nsh run --target windows
nsh run --target macos
nsh run --target linux
```

## Framework

This project uses **NSH 0.10.1**. It does not use Electron, Tauri, or a browser shell.

| Layer | Technology | Role |
| --- | --- | --- |
| Desktop framework | NSH 0.10.1 | Native windows, menus, tray, docking, tables, and packaging |
| UI | TSX | Function components running in the QuickJS engine |
| Business core | Rust nshm `quantfalcon-native` | Quotes, formulas, SQLite, networking, and fail-closed rules |
| Runtime | QuickJS | No DOM, no Node, and no separate React DOM |

- There is no `package.json` / npm frontend project.
- The UI calls framework APIs through `nsh`, `nsh/base`, and `nsh/desktop`.
- Native capabilities enter the Rust core through `import { Core } from "quantfalcon-native"`.
- The Windows host is Win32, the macOS host is AppKit, and the Linux host is GTK.

## Features

- Main window, menus, live quotes, candlesticks, timeshare, Tick, options, and news.
- Local historical data, watchlists, drawings, indicators, formulas, and price alerts.
- Cross-platform desktop architecture: shared UI and business core, without Electron or a full-window WebView.
- Documentation and the application UI are available in ten languages: Simplified Chinese, Traditional Chinese, English, Japanese, Korean, French, German, Spanish, Portuguese, and Russian.
- System tray on macOS, Windows and Linux: closing the window keeps QuantFalcon running in the tray; the tray icon, the Dock/taskbar icon, or a second launch restores it.
- Live trading stays disabled. Prices and fills are not filled with simulated data.

## Cross-platform advantages

QuantFalcon is designed as a cross-platform desktop application. The interface and business rules are not tied to a single operating system's window toolkit.

1. **One source tree, native hosts.** NSH uses a Win32 host on Windows, an AppKit host on macOS, and a GTK host on Linux. The same `App.tsx`, pages, and Rust core can be built for these desktop targets.
2. **Native desktop, not a wrapped web page.** The project does not use Electron, Tauri, a full-window WebView, or a separate React DOM runtime. Windows, menus, toolbars, and tables run on each platform's native desktop host.
3. **UI separated from the business core.** TSX only composes the interface. Quote caches, watchlists, formulas, indicators, historical data, and fail-closed rules live in the Rust core, so those rules do not need to be rewritten when the desktop host changes.
4. **Platform differences stay localized.** Windows uses the system credential store, machine fingerprint, and sound APIs. Other platforms use the corresponding fallback or fail-closed path. Missing capabilities are not filled with simulated quotes or simulated fills.
5. **Current verification scope.** Windows is the fully verified target with installation notes. macOS and Linux are built from the same source and NSH hosts. NSH also provides Web, iOS, and Android development hosts; this project's current documentation and tests remain desktop-focused.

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

## License

This project is licensed under GNU GPL v3.0 only.

SPDX identifier: `GPL-3.0-only`

See [LICENSE](LICENSE) for the complete license text.

Third-party components remain under their original licenses. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Copyright

Copyright (C) 2026 Bevis

Copyright is retained by the respective copyright holders. Contributors retain copyright in their original contributions. See [COPYRIGHT](COPYRIGHT) and [docs/legal/COPYRIGHT.md](docs/legal/COPYRIGHT.md).

## Open Source Policy

Materials that the copyright holder is authorized to license are provided under GNU GPL-3.0-only. Anyone may use, study, modify, and share those materials under that license.

Third-party materials, assets with unconfirmed provenance, and components that still require manual review are not relicensed as GPL merely because they appear in this repository. See [docs/legal/LICENSING.md](docs/legal/LICENSING.md).

## Commercial Use

Commercial use is permitted.

Individuals and organizations may use this project. Copies of the GPL software may be sold. Paid support, deployment, installation, and maintenance services are also permitted. See [docs/legal/COMMERCIAL.md](docs/legal/COMMERCIAL.md).

## Modification Policy

Modification of GPL-3.0-only covered materials is permitted. If a modified version is distributed to others, it must continue to comply with GPL-3.0.

## Redistribution Policy

Redistribution of the covered software, including modified versions, is permitted under GPL-3.0 conditions.

Modified versions distributed to others must comply with GPL-3.0 and provide the Corresponding Source as required by the license.

Distribution must preserve copyright notices, include the license, and pass on the rights granted by GPL-3.0. Additional restrictions that conflict with GPL-3.0, such as a ban on commercial use, modification, or forks, are not permitted.

## Source Code Availability

This repository provides the corresponding source for GPL-3.0-only covered materials. Build commands are listed above. Dependency and third-party information is in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

If a Windows installer is distributed, the GPL-3.0 Corresponding Source obligations still apply.

## Third-Party Components

Third-party libraries, SDKs, fonts, icons, sounds, and other resources retain their original copyrights and licenses. Some assets still require manual provenance review and are not marked as cleared. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Security Policy

See [SECURITY.md](SECURITY.md) to report vulnerabilities privately. Do not disclose active secrets or unfixed vulnerability details in a public issue.

## Disclaimer

See [DISCLAIMER.md](DISCLAIMER.md).
