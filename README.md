# QuantFalcon

<p align="center">
  <a href="README.md">简体中文</a> · <a href="README.en.md">English</a>
</p>

<p align="center">
  <img src="src/assets/brand/quantfalcon.png" alt="QuantFalcon" width="128" />
</p>

Windows 行情交易终端。技术栈：NSH 0.10.1 + TSX + Rust nshm。

```sh
nsh check
nsh test
nsh run --target windows
```

## 功能

- 主窗口、菜单、实时行情、K 线、分时、Tick、期权及资讯。
- 本地历史数据、自选、画线、指标、公式和价格预警。
- 支持简体中文和英语。
- 支持 macOS、Windows、Linux 系统托盘：关闭主窗口后保持托盘运行，点击托盘图标、程序坞/任务栏图标或再次启动可恢复窗口。
- 真实交易保持关闭。价格与成交不会使用模拟数据填充。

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

## 版权声明

Copyright (c) 2026 Bevis。保留所有权利。本声明仅适用于版权持有人拥有或有权授权的内容。

## 源码公开说明

QuantFalcon 是公开源码的软件。其源码公开提供，仅供 GitHub 平台允许的浏览及参考用途。本项目不是开放源代码促进会（OSI）定义的开源软件。

## 使用限制

本项目不授予使用、修改、复制、再发布、再授权或商业利用本项目受版权保护内容的一般性许可。超出授权范围的任何使用均须事先获得版权持有人的书面许可。上述限制不影响 [GitHub 服务条款](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service)授予的权限，包括浏览和 Fork 公开仓库。本项目目前暂不接受第三方贡献，详见 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 许可证

自定义限制性条款详见 [LICENSE](LICENSE)。

## 免责声明

详见 [DISCLAIMER.md](DISCLAIMER.md)。

## 第三方声明

第三方组件仍受其各自许可证约束。详见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

## 安全政策

如需私下报告安全漏洞，请参阅 [SECURITY.md](SECURITY.md)。
