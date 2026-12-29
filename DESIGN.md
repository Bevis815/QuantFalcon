# QuantFalcon 设计标准

目标平台：跨平台桌面，当前完整验证以 Windows 10+ 为主；同一套源码面向 NSH 的 macOS / Linux 宿主。输入以指针和键盘为主。密度按交易终端：控件 24–32pt，表格行 30pt。

## 视觉

- 颜色只使用 `theme.json` 语义 token：`background`、`foreground`、`primary`、`muted`、`border`、`up`、`down`、`warn`。
- 涨跌颜色按国内期货习惯：上涨红、下跌绿。行情未接入时价格栏不着色。K 线蜡烛使用同一组红绿色。
- 圆角：控件 `radius` 6pt，容器 `radius-lg` 8pt。

## 动效清单（主窗口）

| 状态变化 | 工具 | 验证 |
|---|---|---|
| 工作台 Tab 切换 | `Tabs` 指示条原生弹簧 | 待 `nsh run --target windows` 目视 |
| 按钮按下 | `active:` / `hover:` | 待目视 |
| 菜单打开 | 系统菜单 | 待目视 |
| 行情表行悬停 | `DataTable` `rowHover` | 待目视 |

减少动态效果时，指示条应立即就位（NSH Tabs 默认行为）。

## 文案

未实现的能力写明“未接入 / 未实现”，不把空白价格写成 0，不把模拟成交给成真实成交。
