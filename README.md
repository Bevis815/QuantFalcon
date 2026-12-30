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

跨平台桌面行情交易终端。界面使用 TSX，业务核心使用 Rust，整体运行在 NSH 原生桌面框架上。

```sh
nsh check
nsh test
nsh run --target windows
nsh run --target macos
nsh run --target linux
```

## 技术栈

本项目使用的框架是 **NSH 0.10.1**，不是 Electron、Tauri，也不是浏览器套壳。

| 层次 | 技术 | 作用 |
| --- | --- | --- |
| 桌面框架 | NSH 0.10.1 | 原生窗口、菜单、托盘、停靠、表格和打包 |
| 界面 | TSX | 函数组件，运行在 QuickJS 引擎中 |
| 业务核心 | Rust nshm `quantfalcon-native` | 行情、公式、SQLite、网络和失败关闭规则 |
| 运行时 | QuickJS | 无 DOM、无 Node、无独立 React DOM |

- 没有 `package.json` / npm 前端工程。
- 界面通过 `nsh`、`nsh/base`、`nsh/desktop` 调用框架能力。
- 原生能力通过 `import { Core } from "quantfalcon-native"` 进入 Rust 核心。
- Windows 宿主是 Win32，macOS 宿主是 AppKit，Linux 宿主是 GTK。

## 功能

- 主窗口、菜单、实时行情、K 线、分时、Tick、期权及资讯。
- 本地历史数据、自选、画线、指标、公式和价格预警。
- 跨平台桌面架构：共享界面与业务核心，不使用 Electron 或整窗 WebView。
- 文档与应用界面均提供十种语言：简体中文、繁體中文、English、日本語、한국어、Français、Deutsch、Español、Português、Русский。
- 支持 macOS、Windows、Linux 系统托盘：关闭主窗口后保持托盘运行，点击托盘图标、程序坞/任务栏图标或再次启动可恢复窗口。
- 真实交易保持关闭。价格与成交不会使用模拟数据填充。

## 跨平台优势

QuantFalcon 按跨平台桌面架构设计，界面和业务规则不绑定某一种操作系统的窗口工具包。

1. **一套源码，多个原生宿主。** NSH 在 Windows 使用 Win32 宿主，在 macOS 使用 AppKit 宿主，在 Linux 使用 GTK 宿主。同一套 `App.tsx`、页面和 Rust 核心可以面向这些桌面目标构建。
2. **原生桌面，而不是套壳网页。** 项目不使用 Electron、Tauri、整窗 WebView 或独立 React DOM 运行时。窗口、菜单、工具栏和表格走各平台的原生桌面宿主。
3. **界面与业务核心分离。** TSX 只负责组合界面。行情缓存、自选、公式、指标、历史数据和失败关闭规则放在 Rust 核心中，桌面平台切换时不必重写这些规则。
4. **平台差异集中处理。** Windows 上使用系统凭据存储、机器指纹和音效接口。其他平台走对应的降级或失败关闭路径，不会用模拟行情或模拟成交填补缺失能力。
5. **当前验证范围。** Windows 是当前完整验证和安装说明的目标平台。macOS 与 Linux 使用同一套源码和 NSH 宿主构建。NSH 还提供 Web、iOS、Android 等开发宿主，本项目当前文档和测试仍以桌面为主。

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

完整许可证文本见 [LICENSE](LICENSE)。

第三方组件仍受其各自原始许可证约束，详见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

## Copyright

Copyright (C) 2026 Bevis

版权由各自版权持有人保留。贡献者保留其原创贡献的版权。详见 [COPYRIGHT](COPYRIGHT) 与 [docs/legal/COPYRIGHT.md](docs/legal/COPYRIGHT.md)。

## Open Source Policy

本项目以 GNU GPL-3.0-only 提供版权持有人有权授权的材料。任何人可以在遵守该许可证的前提下使用、学习、修改和分享这些材料。

第三方材料、来源尚未确认的资源，以及需要人工审核的组件，不因出现在本仓库中而被重新授权为 GPL。详见 [docs/legal/LICENSING.md](docs/legal/LICENSING.md)。

## Commercial Use

Commercial use is permitted.

个人用户和企业用户都可以使用本项目。可以销售 GPL 软件副本，也可以提供商业支持、部署、安装和维护服务。详见 [docs/legal/COMMERCIAL.md](docs/legal/COMMERCIAL.md)。

## Modification Policy

允许修改本项目中受 GPL-3.0-only 覆盖的材料。修改后的版本如果对外分发，必须继续遵守 GPL-3.0。

## Redistribution Policy

允许在 GPL-3.0 条件下再分发本项目受覆盖的软件及其修改版本。

Modified versions distributed to others must comply with GPL-3.0 and provide the Corresponding Source as required by the license.

对外分发时必须保留版权声明、提供许可证，并保障接收者获得 GPL-3.0 授予的权利。不得额外施加与 GPL-3.0 冲突的限制，例如禁止商业使用、禁止修改或禁止 Fork。

## Source Code Availability

本仓库提供受 GPL-3.0-only 覆盖材料的对应源码。构建方式见上文命令。依赖与第三方说明见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

Windows 安装包如对外分发，必须同时满足 GPL-3.0 对 Corresponding Source 的要求。

## Third-Party Components

第三方库、SDK、字体、图标、音频和其他资源保留其原始版权与许可证。部分资源的来源仍待人工审核，不能视为已经完成合规确认。详见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

## Security Policy

如需私下报告安全漏洞，请参阅 [SECURITY.md](SECURITY.md)。请勿在公开 Issue 中披露有效密钥或未修复漏洞的细节。

## Disclaimer

详见 [DISCLAIMER.md](DISCLAIMER.md)。
