# AGENTS.md — QuantFalcon AI 开发指南

> 面向所有 AI 编程助手（Claude Code、Codex 等）的项目入口文档。新任务开始时先完整阅读本文件，再按需查阅深度文档：
>
> - [ai-docs/ARCHITECTURE.md](ai-docs/ARCHITECTURE.md) — 运行时、启动时序、前端/原生模块地图、数据流、存储与协议、测试地图
> - [ai-docs/CODING_STANDARDS.md](ai-docs/CODING_STANDARDS.md) — TypeScript / Rust 编码规范、测试规范、常见任务手册、常见陷阱
> - [ai-docs/I18N.md](ai-docs/I18N.md) — 界面十种语言、词典补齐规则与新功能语言配置清单
>
> `CLAUDE.md` 只转引本文件，内容以本文件为准。
>
> Cursor 会自动读取本文件。结构化项目规则在 `.cursor/rules/`：红线始终应用，TSX / Rust 按文件附加，验证与模块定位按需引入。规则与本文冲突时以本文为准。

## 1. 项目速览

- **产品**：QuantFalcon —— 跨平台桌面行情交易终端（期货、期权、股票、外盘行情，K 线 / 分时 / Tick，资讯，公式，画线，价格预警，条件筛选）。当前完整验证目标仍以 Windows 10+ 为主；同一套源码面向 NSH 的 macOS / Linux 桌面宿主。输入以指针和键盘为主，密度按交易终端设计（见 `DESIGN.md`）。
- **技术栈**：NSH 0.10.1 桌面框架 + TSX（QuickJS 引擎，无 DOM / Node）+ Rust 原生模块 `quantfalcon-native`（NSH nshm，Rust 2024 edition）。不是 Electron、Tauri 或浏览器套壳。
- **入口**：`App.tsx`（TSX，`mount(() => <Root />)`）；原生层在 `ext/quantfalcon-native/`，经 `nsh.json` 的 `dependencies` 以 path 依赖引入。
- **数据**：真实行情来自本机 QuantFalcon 安装目录配置的行情服务器（8206 行情 / 8211 TAS / 8213 资讯）与本地 CodeTable、`.dat`、SQLite。**真实交易保持关闭**；未接入、未解码、未知的数据一律留空或报错，绝不伪造。
- **许可**：本项目受版权保护的原创材料按 **GNU GPL-3.0-only** 授权，见 `LICENSE`。第三方组件仍受其原始许可证约束。贡献规则见 `CONTRIBUTING.md`。不要擅自改写 `LICENSE` 正文。
- **语言**：项目文档以中文为主，README 另有十种语言版本；代码注释以英文为主；用户可见文案以中文为源语言，界面支持简体中文、繁體中文、English、日本語、한국어、Français、Deutsch、Español、Português、Русский。新增功能必须按 [ai-docs/I18N.md](ai-docs/I18N.md) 同步全部词典。

## 2. 常用命令

| 目的 | 命令 | 说明 |
|---|---|---|
| 类型检查 + Rust 检查 | `nsh check` | 先 `cargo check` 再 TS 类型检查；通常约 40 秒，构建状态变化后可能需数分钟。基线：0 error，仅 1 条 nsh 警告（部分导出项缺少文档注释） |
| 结构化诊断（适合 AI） | `nsh check --format json` | stdout 输出 JSON（`errors` / `warnings` / `diagnostics`），stderr 输出步骤日志 |
| 运行全部 TSX 测试 | `nsh test` | headless，每个测试文件独立引擎。**首次运行**会先编译 Rust crate 与 headless runner（本机实测约 9 分钟：2m30s + 6m52s），之后单文件测试不到 1 秒 |
| 运行单个测试文件 | `nsh test src/chart-geom.test.ts` 或 `nsh test App.test.tsx` | |
| 按名称过滤测试 | `nsh test --filter "关键词"` | 过滤 TSX 测试名；若配置了 Rust 测试也会过滤 |
| Rust 单元测试 | `cargo test --manifest-path ext/quantfalcon-native/Cargo.toml` | `nsh test` **不会**自动运行它（`nsh.json` 没有 `"rust"` 字段） |
| 只跑某个 Rust 测试 | `cargo test --manifest-path ext/quantfalcon-native/Cargo.toml 名称子串` | |
| 开发运行（热重载） | `nsh run` 或 `nsh run --target windows` | 默认宿主是本机 OS（macOS 为 AppKit）；README 约定的目标平台命令是 `--target windows` |
| 构建 / 打包 | `nsh build`；`nsh package --target windows` | 产物默认在 `.nsh/out/` |

**当前基线（2026-12 于 macOS 验证）**

- `nsh check`：0 error；1 条 `nsh-warning`（`quantfalcon-native` 有若干导出项缺文档注释）。不要新增类型错误。
- `cargo test`：393 passed，**3 failed**，6 ignored。3 个失败是既有问题，与改动无关：
  - `formula::tests::drawline1_connects_marked_highs`
  - `market::kline_network::tests::day_response_reads_first_segment_records`
  - `market::query::historical_provider::tests::nsh_reads_j2701_history_through_historical_provider`（依赖本地 `private/` 测试夹具）
- 没有 `private/` 本地组件与 `/testdata/` 时，登录路径走失败关闭桩，属预期行为。

## 3. 红线（必须遵守）

1. **不造假数据（fail closed）**：行情、成交、K 线、财务数字等，没有真实来源时保持空字符串 `""`、界面上 `—` / `----` / “未接入 / 未实现”，或返回 `CoreError::not_connected` / `CoreError::not_implemented`。**不要**写 0、随机数、模拟行情或模拟成交来“填充”。大量测试会断言空价格，`DESIGN.md` 明确要求“不把空白价格写成 0，不把模拟成交给成真实成交”。
2. **真实交易保持关闭**：`trading.rs` 默认 `Paper`，`login_live` 返回 `CoreError::LiveTradingDisabled`，`place_order` 失败关闭；前端用 `src/trade-entries.ts` 的 `TRADE_ENTRIES = false` 隐藏交易入口（账户菜单、交易面板等）。不要擅自打开它或实现真实下单、资金划转。
3. **不碰私有登录与凭据**：`private/`（根目录）与 `ext/quantfalcon-native/private/` 仅本地存在、被 gitignore；公开构建缺少它们，登录走 `quote/public/*` 的失败关闭桩。禁止创建/恢复 `private/` 文件、伪造账号密码、把任何密钥/口令/令牌写进代码、测试、日志、文档或提交；不要修改 `build.rs` 对 `quantfalcon_private_login` / `quantfalcon_local_data` / `quantfalcon_local_settings` 的判定，也不要新增依赖私有组件的分支。
4. **不手改生成物**：`.nsh/**` 全部是生成/缓存（包括 `.nsh/types/quantfalcon-native.d.ts` 与 `.nsh/types/nsh/*.d.ts`）；`Cargo.lock` 只由 cargo 更新；`THIRD_PARTY_NOTICES.md` 不随代码改动。
5. **不新增依赖除非任务确实需要**：当前 Rust 依赖见 `ext/quantfalcon-native/Cargo.toml`，包括 `nsh-core`、`nsh-base`、`rusqlite`（bundled）、`encoding_rs`、`serde_json`、`ureq`、`adk-rust`、`tokio` 等，以及仅 Windows 的 `windows-sys`。新增依赖要同步 `Cargo.toml` / `Cargo.lock`，并更新第三方声明。
6. **`unsafe` 仅限 Windows FFI**：现有 `unsafe` 全部位于 `#[cfg(windows)]` 的 windows-sys 调用（凭据管理器、系统时间、声卡、网卡、DPI/IME 等）与密码内存零化。所有平台相关代码必须保证在 macOS/Linux 上仍能 `cargo check` / `cargo test`（提供非 Windows 回退）。
7. **尊重 gitignore 的本地文件**：`/docs/` 下除 `docs/legal/` 以外的材料、`/reference/`、`/testdata/`、`/private/`、`/ext/quantfalcon-native/private/`、`*.secret`、`*.sqlite*`、`*.pcap*`、`_audit_out/`、`P2_LOCAL_R1*.md`、`QUANTFALCON_功能核查与后续计划书.md` 等都是本地文件：不要加入版本库，也不要让代码或测试依赖它们（测试夹具应内联构造，或用 `local_fixture!` 条件加载）。AI 文档因此放在 `ai-docs/`，**不要挪进 `/docs/`**。`docs/legal/` 是公开的许可证说明，可以保留在版本库中。
8. **用户可见文案保持十种语言**：中文是源语言。新增或修改界面文案时，同步写入全部非源语言词典（`src/i18n/en.ts`、`zh-TW.ts`、`ja.ts`、`ko.ts`、`fr.ts`、`de.ts`、`es.ts`、`pt.ts`、`ru.ts`；市场/品种类词条放对应 `*-market.ts`）。界面文字一律走 `src/ui/localized` 的 `Text` / `Canvas` 或显式 `tr()`，不要直接使用 `nsh` 原生 `Text` 渲染中文。细则见 `ai-docs/I18N.md`。
9. **最小改动，范围克制**：只改任务需要的文件；不做顺手重构、不扩需求、不全局换肤、不删既有防御性分支（大量 `#[allow(dead_code)]`、fail-closed 分支与“未知”占位是有意保留的）。

## 4. 架构速记

```
TSX (QuickJS)                          Rust: quantfalcon-native (nshm)
┌───────────────────────────┐  import   ┌──────────────────────────────────────┐
│ App.tsx  Root/App 外壳     │─────────▶│ Core (lib.rs #[module] 门面, 约220 个 │
│ src/pages/*  工作台页面     │  Core.*  │ 方法)：同步 pub fn / 异步 pub async fn │
│ src/menus/*  菜单与对话框   │◀─────────│ DTO (JsObject) → .nsh/types/*.d.ts    │
│ src/ui/*     共享控件       │  DTO /   │ 业务模块: quote/ market/ transport/   │
│ src/store.ts 全局状态信号   │  异常     │ formula* drawings storage screener …  │
│ src/i18n/*   翻译           │          │ 本地磁盘 / SQLite / TCP 8206·8211·8213 │
└───────────────────────────┘          └──────────────────────────────────────┘
```

- **NSH 运行时**：TSX 跑在 QuickJS（无 DOM、无 Node）。UI = 函数组件 + 细粒度 `signal`。`nsh` 提供 `View/Scroll/Canvas/signal/computed/effect/batch/keymap/mount` 等；`nsh/base` 提供 `DockArea/Toolbar/Tabs/DataTable/Menu/...` 控件；`nsh/desktop` 提供 `Window/Menu/Application/displays`。全局 `If` / `Each` 无需导入。
- **原生调用**：所有原生能力经 `import { Core } from "quantfalcon-native"`。Rust 的 snake_case 自动导出为 TS camelCase（`load_watchlist` → `loadWatchlist`，DTO 字段 `market_id` → `marketId`）。声明由 nsh 生成到 `.nsh/types/quantfalcon-native.d.ts`，**勿手改**。
  - 同步 `pub fn`：在 UI 线程执行，必须只做内存读取或轻量计算。
  - 异步 `pub async fn`：TSX 返回 `Promise<T>`，Rust 实现用 `nsh_core` 的 `blocking(move || …)` 把磁盘 / SQLite / 阻塞网络放到阻塞线程池（`lib.rs` 中所有 `load_*` / `save_*` 的固定写法）。
  - 返回 `Result<T, CoreError>` 的方法在 TSX 中**抛异常**（Promise 拒绝）；`CoreError` 的 `Display` 文本即错误消息。调用方用 `try/catch` 捕获并把 `String(error)` 写入状态提示。
- **状态模型**：前端状态是模块级 `signal`，集中在 `src/store.ts`（行情、自选、K 线、指标、画线、公式、条件单、预警、历史查询）与 `src/pages/kline-chart-state.ts`（K 线面板开关）、`src/menus/state.ts`（持久化设置、已保存页面、对话框开关、锁屏）、`src/pages/trade-store.ts`（提示消息）。约定：导出读函数 `foo()` 与写函数 `setFoo()`，组件订阅信号，副作用放 `effect`。
- **外壳**：`App.tsx` 的 `Root` 根据 `Core.startupScreenEnabled()` 决定先显示启动画面 `StartupScreen`（调用 `Core.startupLogin()` 并轮询 `Core.startupLoginStatus()`）还是直接进主窗口。主窗口 `<App/>` = 工具栏 + `DockArea` 面板（`quotes` / `kline` / `trade` / `formula` / `tools`，可拖出为独立窗口，布局持久化）+ 底部页面栏 + 全局对话框层（`IndicatorDialogs`、`AlertDialogs`、`SystemDialogs`、`PersonalDialogs` 等）。`effect` 每 500ms 触发 `refreshLiveQuotes()`、`monitorTick()`、`tickClock()`。
- **行情主链路**：`store.refreshLiveQuotes()` → `Core.quantfalconMarketEnsureLogin()` / `quantfalconMarketStatus()` → 已认证则 `quantfalconMarketEnsureBoard()` 订阅当前列表 → `refreshFromCore()` 拉取 `Core.quoteRows()` 等 → 递增 `liveTick` 信号驱动重绘。Rust 侧 `quote/live.rs` 负责 8206 行情会话（通道 0/1/2/4、登录、心跳、组包、`0x47` / `0x8000` 解析），`market/quantfalcon/bridge.rs` 是对 TSX 的桥。
- **历史数据**：`market/query.rs` 是只读查询门面（HistoricalProvider：SQLite 缓存、已确认的 `.dat` 文件、本地分时快照，不联网、可取消）；`quote/` 另提供经认证 8206 会话的实时 K 线 / 分时 / Tick 请求。缺失或未解码的周期失败关闭。
- **前端结构**：`src/pages/*` 每个工作台/子页面一个文件；`src/menus/*` 顶部菜单、底部页面栏、监视器与对话框；`src/ui/*` 共享控件（`localized` 的 `Text`/`Canvas` 自动翻译）；`src/i18n/*` 词典与 `tr()`；纯逻辑（几何、绘制路径、显示规则、预警规则、K 线形态等）拆到无 UI 依赖的 `.ts` 模块并配 `.test.ts`。

更详细的模块地图、数据流与存储 schema 见 [ai-docs/ARCHITECTURE.md](ai-docs/ARCHITECTURE.md)。

## 5. 目录导航

| 路径 | 内容 |
|---|---|
| `App.tsx` | TSX 入口：`Root`（启动画面/主窗口切换）、`App`（工具栏、停靠面板、快捷键、全局对话框、500ms 循环）、`Shell` |
| `App.*.test.tsx` | 根级端到端 UI 测试（`nsh/test` `open("./App.tsx", …)`）：主界面、K 线、菜单、语言、品牌、筛选、启动页、键盘精灵等 |
| `nsh.json` / `nsh.lock` | 应用清单（id `com.quantfalcon.terminal`、深色外观、主题 `theme.json`、依赖 `quantfalcon-native`）与锁定文件 |
| `theme.json` | 主题语义 token（`background`/`foreground`/`primary`/`muted`/`border`/`up`/`down`/`warn` 等，当前深色黑黄配色、圆角 0px） |
| `DESIGN.md` | 设计标准：红涨绿跌、控件 24–32pt、表格行 30pt、动效清单、文案要求（未实现写“未接入 / 未实现”） |
| `src/store.ts` | 前端全局状态与 Core 调用中枢（约 2100 行） |
| `src/pages/` | 工作台与子页面（行情、K 线、分时、Tick、资讯、F10、公式、工具、筛选、期权、启动页等） |
| `src/menus/` | 顶部菜单项、菜单状态与持久化、页面管理、监视器、预警引擎、各类对话框 |
| `src/ui/` | 共享控件：`localized.tsx`（自动翻译的 `Text`/`Canvas`）、`button`、`input`、`tabs`、`data-table`、`dialog-kit`（经典浅色弹窗套件）、`top-menu`、`toolbar-icon` 等 |
| `src/i18n/` | `tr()`、`language` 信号、`LANGUAGES`（10 种界面语言）、各语言词典与 `*-market.ts`、`brandText()` |
| `src/assets/` | 品牌图、工具栏图标（含 `@1.5x`）、公式图标、光标等静态资源（直接 `import` 使用） |
| `ext/quantfalcon-native/` | Rust 原生模块：`src/lib.rs` 是 `Core` 门面与 DTO；其余按领域分模块；`formula/`（随包 `.XTRD` 公式库）、`sound/`（提示音）、`examples/`（手动探针程序，带真实网络访问，别在测试里运行） |
| `ext/quantfalcon-native/build.rs` | 构建期生成 `local_values.rs` / `local_data.rs`，判定三个私有 cfg（见 ARCHITECTURE.md） |
| `.nsh/` | 生成物与缓存（类型声明、Linux sysroot、构建产物），gitignore，不要手改 |
| `scripts/linux-sysroot.py` | 本地脚本（当前未跟踪）：下载 Ubuntu GTK4 开发包到 `.nsh/linux-sysroot`，供交叉构建 Linux runner 使用 |
| `ai-docs/` | 本 AI 文档集 |
| `README.md` / `README.en.md` / `LICENSE` / `DISCLAIMER.md` / `SECURITY.md` / `CONTRIBUTING.md` / `THIRD_PARTY_NOTICES.md` | 项目公开文档与法律文件 |

## 6. 编码规范摘要

完整规范、代码骨架与反例见 [ai-docs/CODING_STANDARDS.md](ai-docs/CODING_STANDARDS.md)。

### TypeScript / TSX

- 文件 kebab-case（`quote-workbench.tsx`、`kline-chart-state.ts`）；组件函数 PascalCase；模块内工具函数 camelCase；类型/接口 PascalCase。
- **没有** `export default`、没有 class 组件、没有 `as any` / `@ts-ignore`、没有 `console.log`、没有 `TODO/FIXME`。保持现状。
- 共享状态用模块级 `signal`，导出只读访问器 `export const foo = () => fooSignal();` 与写函数 `export function setFoo(...)`；派生用 `computed`，多处更新用 `batch`，`effect` 里创建的定时器/绑定必须返回清理函数。
- 调用 Core：同步快、异步用 `await`；**所有可能失败的 Core 调用都包 `try/catch`**，把 `String(error)` 写进对应状态提示信号（如 `note.set(String(error))`），或保持既有“失败不打断刷新”的注释分支。
- 用户可见文字写在 JSX 里用 `src/ui/localized` 的 `Text` / `Canvas`（自动 `tr()`）；`title`、`accessibilityLabel`、传给菜单项的 `label` 等非 Text 场景显式 `tr(...)`。新增中文文案时同步全部界面语言词典。
- `accessibilityLabel` 同时是测试选择器（`app.press("label:行情列表")`、`app.waitFor("主力合约")`），改标签前先搜测试。
- 几何/绘制/显示规则等纯逻辑放无 UI 依赖的 `.ts` 模块并写同名单测；图表坐标只存数据坐标（时间戳、价格），不存像素。
- 样式用 `class` 字符串（工具类 + 主题 token 如 `bg-background`、`text-foreground`、`text-up`、`text-down`、`border-border`、`rounded-(--radius)`）。共享控件优先 token；经典弹窗套件（`src/ui/dialog-kit.tsx`、`src/ui/top-menu.tsx`）与启动页沿用既有的固定浅色配色，不要混改风格。

### Rust

- 每个模块文件顶部写 `//!` 文档说明职责与失败关闭边界；新模块要在父模块 `mod` 列表中声明；私有实现用 `pub(crate)`，不必要不 `pub`。
- 对 TSX 暴露的每个 `pub` 项（`Core` 方法、DTO 结构体及字段）写 `///` 文档注释——nsh 会把它变成 TS 声明的 JSDoc，缺注释会被 `nsh check` 警告。
- DTO 用 `#[derive(Debug, Clone, PartialEq, Eq, JsObject)]`（含浮点时去掉 `Eq`）；数值对外一律用 `String`（空字符串表示缺失），内部保留 `Option<f64>` 等强类型。字段 snake_case，TSX 侧自动 camelCase。
- 错误统一 `crate::error::CoreError`：`CoreError::invalid(module, msg)`、`not_connected`、`not_implemented`、`storage`、`LiveTradingDisabled`。失败关闭，不返回编造值。
- `impl Core` 的同步方法只做内存操作；会阻塞磁盘/SQLite/网络的写 `pub async fn`，使用固定模式：
  ```rust
  pub async fn load_thing() -> Result<ThingDto, error::CoreError> {
      let dir = data_dir();
      blocking(move || {
          storage::bind_runtime_dir(dir);
          // 阻塞工作
      })
      .await
      .map_err(|_| error::CoreError::storage("thing load task failed"))?
  }
  ```
- 全局状态用 `static X: Mutex<T>` / `LazyLock<Mutex<T>>`，加锁用 `lock().unwrap_or_else(|e| e.into_inner())`（容忍毒锁，不 `unwrap`）；后台线程用 `std::thread` + `mpsc`，没有 async 运行时依赖。
- Windows 专属代码放 `#[cfg(windows)]` 并提供其他平台回退；`unsafe` 必须有明确安全理由注释。
- 测试写在同文件 `#[cfg(test)] mod tests { use super::*; … }`，大模块可用同目录 `tests.rs`；涉及 SQLite 的测试先取 `storage::test_guard()`；socket 测试只用回环地址和 `TestData`；绝不连接真实服务器或写入真实凭据。

## 7. 常见任务速查

| 任务 | 主要改动位置 | 验证 |
|---|---|---|
| 新增/修改原生接口 | `ext/quantfalcon-native/src/lib.rs`（`Core` 方法 + DTO）与对应领域模块 | `nsh build`（或 `nsh test`/`nsh run`）会按 Rust 源码更新 `.nsh/types/quantfalcon-native.d.ts`（内容未变则不改写）→ `nsh check` → `cargo test` → 相关 `nsh test` |
| 新增持久化设置 | `src/menus/state.ts` 用 `saved(key, initial, accept)`；Rust 侧无需改（`settings.rs` 自动存 `ui_state` 的 `set:<key>`） | 对应 App 测试 / 单测 |
| 新增界面文案 | 中文写在代码处 + 全部非源语言词典补同一键（见 `ai-docs/I18N.md`） | `nsh test src/i18n/catalog.test.ts`、`App.language.test.tsx` |
| 新增对话框/独立窗口 | `src/menus/*-dialogs.tsx` 或 `src/ui/dialog-kit.tsx` 的 `Dialog`；需要 `DialogName` 时加进 `src/menus/state.ts`，在 `App.tsx` 渲染 | 对应 App 测试（`app.press` / `app.waitFor`） |
| 新增纯逻辑（几何/规则/格式） | `src/**/*.ts`（无 UI 依赖）+ 同名 `.test.ts` | `nsh test <file>.test.ts` |
| 新增页面/工作台面板 | `src/pages/*.tsx`、`src/store.ts`（或 `*-state.ts`）信号、必要时 `App.tsx` 的 `renderPanel` | `nsh check` + App 测试 |
| 修改行情/历史数据解析 | `quote/`、`market/` 下对应模块 + 模块内单测；保持失败关闭 | `cargo test` + `nsh test App.r1c.test.tsx` 等 |
| 调整预警/雷达规则 | 纯规则 `src/menus/alert-engine.ts`（配 `alert-engine.test.ts`）；轮询 `src/menus/monitor.ts` | `nsh test src/menus/alert-engine.test.ts` |

## 8. 完成前检查清单

1. `nsh check` 无新增 error（留意 nsh 警告：新增导出项要写 `///` 文档）。
2. 改动的 Rust 模块：`cargo test --manifest-path ext/quantfalcon-native/Cargo.toml` 不新增失败（3 个既有失败除外）。
3. 改动的 TSX/TS：跑对应 `nsh test <文件>` 或 `nsh test --filter …`；动到外壳/菜单/行情时跑相关 `App.*.test.tsx`。
4. 没有伪造数据、没有打开交易、没有引入凭据或私有组件、没有改生成物与法律文件。
5. 新增用户可见中文已写入全部界面语言词典；新增导出 Rust 项有文档注释。
6. 报告结果时如实说明未验证的部分（例如本机无法目视 Windows 宿主效果时，写明只做了 headless 测试与 `nsh check`）。
