# QuantFalcon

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
- 真实交易保持关闭。价格与成交不会使用模拟数据填充。

## 本地登录组件

登录帧的构建代码、相关编码逻辑和内置登录凭据保存在 `ext/quantfalcon-native/private/`，该目录已被 Git 忽略。本地存在这些文件时，构建会使用原有登录逻辑。

从仓库获取的新副本不包含这些文件，项目仍可编译，但实时数据登录不可用。需要实时数据时，请单独恢复本地私有目录。

## 本地数据配置

本地数据目录、服务地址和兼容性设置可保存在 `ext/quantfalcon-native/private/local_values.txt`，该文件已被 Git 忽略。没有此文件时，构建使用 QuantFalcon 默认设置。可通过 `QUANTFALCON_HOME`、`QUANTFALCON_DATA_DIR`、`QUANTFALCON_SYS_DIR` 和 `QUANTFALCON_CODETABLE_DIR` 环境变量指定默认构建读取的数据位置。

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
