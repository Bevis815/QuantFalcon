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

跨平台桌面行情交易終端。介面使用 TSX，業務核心使用 Rust，整體執行在 NSH 原生桌面框架上。

```sh
nsh check
nsh test
nsh run --target windows
nsh run --target macos
nsh run --target linux
```

## 技術棧

本專案使用的框架是 **NSH 0.10.1**，不是 Electron、Tauri，也不是瀏覽器套殼。

| 層次 | 技術 | 作用 |
| --- | --- | --- |
| 桌面框架 | NSH 0.10.1 | 原生視窗、選單、托盤、停靠、表格和打包 |
| 介面 | TSX | 函式元件，執行在 QuickJS 引擎中 |
| 業務核心 | Rust nshm `quantfalcon-native` | 行情、公式、SQLite、網路和失敗關閉規則 |
| 執行階段 | QuickJS | 無 DOM、無 Node、無獨立 React DOM |

- 沒有 `package.json` / npm 前端工程。
- 介面透過 `nsh`、`nsh/base`、`nsh/desktop` 呼叫框架能力。
- 原生能力透過 `import { Core } from "quantfalcon-native"` 進入 Rust 核心。
- Windows 宿主是 Win32，macOS 宿主是 AppKit，Linux 宿主是 GTK。

## 功能

- 主視窗、選單、即時行情、K 線、分時、Tick、選擇權及資訊。
- 本地歷史資料、自選、畫線、指標、公式和價格預警。
- 跨平台桌面架構：共享介面與業務核心，不使用 Electron 或整窗 WebView。
- 文件與應用介面均提供十種語言：簡體中文、繁體中文、English、日本語、한국어、Français、Deutsch、Español、Português、Русский。
- 支援 macOS、Windows、Linux 系統托盤：關閉主視窗後保持托盤執行，點擊托盤圖示、程式塢/工作列圖示或再次啟動可恢復視窗。
- 真實交易保持關閉。價格與成交不會使用模擬資料填充。

## 跨平台優勢

QuantFalcon 按跨平台桌面架構設計，介面和業務規則不綁定某一種作業系統的視窗工具包。

1. **一套原始碼，多個原生宿主。** NSH 在 Windows 使用 Win32 宿主，在 macOS 使用 AppKit 宿主，在 Linux 使用 GTK 宿主。同一套 `App.tsx`、頁面和 Rust 核心可以面向這些桌面目標建置。
2. **原生桌面，而不是套殼網頁。** 專案不使用 Electron、Tauri、整窗 WebView 或獨立 React DOM 執行階段。視窗、選單、工具列和表格走各平台的原生桌面宿主。
3. **介面與業務核心分離。** TSX 只負責組合介面。行情快取、自選、公式、指標、歷史資料和失敗關閉規則放在 Rust 核心中，桌面平台切換時不必重寫這些規則。
4. **平台差異集中處理。** Windows 上使用系統憑證儲存、機器指紋和音效介面。其他平台走對應的降級或失敗關閉路徑，不會用模擬行情或模擬成交填補缺失能力。
5. **目前驗證範圍。** Windows 是目前完整驗證和安裝說明的目標平台。macOS 與 Linux 使用同一套原始碼和 NSH 宿主建置。NSH 還提供 Web、iOS、Android 等開發宿主，本專案目前文件和測試仍以桌面為主。

## Build and Packaging

打包由 `make` 驅動；執行 `make help` 可查看完整目標列表。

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

跨平台打包方式：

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

需求：`nsh` 0.10.1、Rust 工具鏈、`cargo-zigbuild`、`zig` 和 `python3`；`make icons` 另外需要 Pillow。`make doctor` 會報告缺少哪些元件。

---

## License

This project is licensed under GNU GPL v3.0 only.

SPDX identifier: `GPL-3.0-only`

完整授權條款見 [LICENSE](LICENSE)。

第三方元件仍受其各自原始授權約束，詳見 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

## Copyright

Copyright (C) 2026 Bevis

著作權由各自權利人保留。貢獻者保留其原創貢獻的著作權。詳見 [COPYRIGHT](COPYRIGHT) 與 [docs/legal/COPYRIGHT.md](docs/legal/COPYRIGHT.md)。

## Open Source Policy

本專案以 GNU GPL-3.0-only 提供著作權人有權授權的材料。任何人都可以在遵守該授權的前提下使用、學習、修改和分享這些材料。

第三方材料、來源尚未確認的資源，以及需要人工審核的元件，不因出現在本倉庫中而被重新授權為 GPL。詳見 [docs/legal/LICENSING.md](docs/legal/LICENSING.md)。

## Commercial Use

Commercial use is permitted.

個人使用者與企業使用者都可以使用本專案。可以銷售 GPL 軟體副本，也可以提供商業支援、部署、安裝和維護服務。詳見 [docs/legal/COMMERCIAL.md](docs/legal/COMMERCIAL.md)。

## Modification Policy

允許修改本專案中受 GPL-3.0-only 覆蓋的材料。修改後的版本如果對外散布，必須繼續遵守 GPL-3.0。

## Redistribution Policy

允許在 GPL-3.0 條件下再散布本專案受覆蓋的軟體及其修改版本。

Modified versions distributed to others must comply with GPL-3.0 and provide the Corresponding Source as required by the license.

對外散布時必須保留著作權聲明、提供授權條款，並保障接收者獲得 GPL-3.0 授予的權利。不得額外施加與 GPL-3.0 衝突的限制，例如禁止商業使用、禁止修改或禁止 Fork。

## Source Code Availability

本倉庫提供受 GPL-3.0-only 覆蓋材料的對應原始碼。建置方式見上文命令。相依套件與第三方說明見 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

Windows 安裝包如對外散布，必須同時滿足 GPL-3.0 對 Corresponding Source 的要求。

## Third-Party Components

第三方函式庫、SDK、字型、圖示、音訊和其他資源保留其原始著作權與授權。部分資源的來源仍待人工審核，不能視為已經完成合規確認。詳見 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

## Security Policy

如需私下回報安全漏洞，請參閱 [SECURITY.md](SECURITY.md)。請勿在公開 Issue 中揭露有效金鑰或未修復漏洞的細節。

## Disclaimer

詳見 [DISCLAIMER.md](DISCLAIMER.md)。
