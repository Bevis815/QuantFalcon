# QuantFalcon 架构与模块地图

> 本文是 [AGENTS.md](../AGENTS.md) 的深度补充，面向需要理解整体设计、定位代码或修改数据链路的 AI 任务。
> 内容基于当前仓库（分支 `main`）源码整理；若与代码冲突，以代码为准并及时更新本文。

## 1. 技术栈与 NSH 运行时

- **框架**：NSH 0.10.1（CLI 位于 `~/.local/bin/nsh`，`nsh --version` → `nsh 0.10.1`）。应用清单 `nsh.json`：
  - `name: QuantFalcon`，`id: com.wh6rebuild.terminal`，`version: 0.1.0`，`build: 1`，`appearance: dark`，`theme: theme.json`
  - `icon: src/assets/brand/quantfalcon.png`，`window.title: QuantFalcon`，`singleInstance: true`
  - `dependencies.quantfalcon-native.path: ext/quantfalcon-native`（本地 nshm，锁在 `nsh.lock`）
- **构建与运行**：`nsh` 把 TSX 打包为 QuickJS 字节码；运行时是原生宿主（Windows 目标为 Win32 宿主；本机开发默认 macOS AppKit；`--target` 还支持 linux / web / tui / gpui / ios / android）。**没有 DOM、没有 Node、没有 npm/package.json**。TS 类型由 `nsh check` 用 TypeScript 7 原生的 `tsc` 检查（扩展自 `.nsh/tsconfig.json`）。
- **自动生成的类型**：`.nsh/types/quantfalcon-native.d.ts`（由 Rust 源码生成，含 JSDoc）、`.nsh/types/nsh/*.d.ts`（框架 API）、`.nsh/types/{fs,net,os,process,websocket}.d.ts`、`.nsh/types/standard/*`。`.nsh/` 整个目录被 gitignore，属于生成物，**不要手改**。
- **前端可用的模块**（见 `.nsh/types/nsh/`）：
  - `nsh`：`View`、`Text`、`Scroll`、`Image`、`Canvas`、`List`、`signal`、`computed`、`linkedSignal`、`effect`、`batch`、`untracked`、`keymap`、`mount`、`windowSize`、`pixelRatio`、`Picker` 等；全局 `If`、`Each`。
  - `nsh/base`：`DockArea`、`Toolbar`、`Tabs`/`Tab`、`DataTable`、`Button`、`Input`、`Checkbox`、`Menu`/`MenuItem`/`MenuSeparator`/`Submenu`、`Scrollbar` 等控件。
  - `nsh/desktop`：`Application`、`Window`、`Menu`、`displays`、`currentWindow`、`pickSavePath`、`openPath` 等桌面能力。
  - 运行时标准库：`fs`、`fs/promises`、`process`、`os`、`net`、`websocket`、`Buffer` 等（见 `.nsh/types/`）；但**重型 I/O、磁盘、Socket 应放 Rust 原生层**（`lib.rs` 顶部注释的明确约定）。
- **测试框架**：`nsh/test` 提供 `test`、`open`、`expect`；`open("./App.tsx", { width, height, platform: "windows", … })` 在独立引擎中打开整个应用，返回可驱动的 `App`（`waitFor`、`press`、`type`、`scroll`、`texts`、`layout` 等）。

## 2. 前端 ↔ 原生 调用约定

- 原生模块由 `ext/quantfalcon-native/src/lib.rs` 注册：

  ```rust
  #[native_module("quantfalcon-native")]
  fn native(registry: &mut Registry) { registry.module::<Core>(); }

  #[module] pub struct Core;
  #[module] impl Core {
      /// 文档注释 → TS 声明里的 JSDoc
      pub fn status() -> RuntimeStatus { … }
      pub async fn load_watchlist() -> Result<Vec<QuoteRowDto>, error::CoreError> { … }
  }
  ```

- **命名转换**：Rust `snake_case` → TS `camelCase`（方法 `quantfalcon_market_ensure_board` → `quantfalconMarketEnsureBoard`，字段 `market_id` → `marketId`，参数同理）。TSX 只使用 camelCase 名，Rust 只写 snake_case。
- **导出形状**（见 `.nsh/types/quantfalcon-native.d.ts` 的 `CoreModule`）：
  - `pub fn` 返回值直接返回；返回 `Result<T, CoreError>` 的方法在成功时返回 `T`，失败时**向 TSX 抛异常**（错误文本为 `CoreError` 的 `Display`）。
  - `pub async fn` 在 TSX 返回 `Promise<T>`；`Result` 的 `Err` 表现为 Promise 拒绝。
  - DTO 是 `#[derive(…, JsObject)]` 结构体，字段对 TSX 可见；文档注释随生成。
- **线程模型**：同步方法在引擎（UI）线程运行，必须只做内存读取或轻量计算；`pub async fn` 由 NSH 运行时调度，项目内统一用 `nsh_core::prelude::blocking(move || …).await` 把阻塞工作丢到阻塞线程池（见 `Core::load_watchlist`、`Core::load_dock_layout` 等）。异步方法里遵循固定套路：先 `let dir = data_dir();`，闭包里 `storage::bind_runtime_dir(dir);`，再用 `.map_err(|_| CoreError::storage("… task failed"))` 处理 JoinError。
- **TSX 侧调用习惯**：同步且可能失败的调用要 `try/catch`；异步用 `await` 并 `catch`，或 `.then/.catch`。错误文本写入某个 `signal` 提示（如 `note.set(String(error))`），不要静默吞掉（除非有注释说明“失败不打断刷新”之类的既有设计）。
- **`Core` 门面规模**：`lib.rs` 约 4600 行、约 220 个公开方法（`pub fn` / `pub async fn`），覆盖：运行状态、自选列表、停靠布局、合约目录查询（CodeTable/板块/期权链/键盘精灵搜索）、筛选器与指数成分、五档盘口/报价字段/Tick、公式库与公式执行、画线与图形计算、条件单草案、价格预警、设置与导入导出、行情会话（`quantfalcon_market_*`）、统一只读查询与历史提供者（`market_query_*`、`market_request_*`）、资讯（`news_*`、`info_chain*`）、F10、本地设置等。**具体业务逻辑应写在对应领域模块，`Core` 只做参数适配与 DTO 转换。**

## 3. 启动时序与主循环（TSX）

1. **入口**：`App.tsx` 末尾 `mount(() => <Root />)`。
2. **`Root`**（`App.tsx` 底部）：
   - `showStartup = props.showStartup ?? Core.startupScreenEnabled()`。`startup_screen_enabled()` = `!bridge::test_process()`：可执行文件名包含 `headless`、`nsh-test`、`nsh_test`、`-test` 或以 `test.exe` 结尾时视为测试进程，**测试直接进主工作区**（`App.*.test.tsx` 因此不必等启动页）。
   - 启动页窗口 `id="startup"`（`frame="none"`、居中、按主屏尺寸计算 1024:431 比例 + 127 高度）渲染 `StartupScreen`；主窗口 `id="main"`（1280×900，标题 `QuantFalcon      期货行业分类`）渲染 `<App />`。
   - 启动页 `onFinish` 后保留 splash 到主窗口存在（最多 1500ms）；若 splash 在主窗口出现前关闭则 `Application.quit()`。
3. **`StartupScreen`**（`src/pages/startup-screen.tsx`）：
   - 初始 5 个会话：实时行情 / 历史行情 / 期权行情 / TAS 数据 / 资讯服务，状态 `pending` → `authenticated` / `failed` / `rejected` / `skipped` / `timeout`。
   - `effect` 立即调用 `Core.startupLogin()`（Rust `startup::start()`：若 `bridge::autostart_allowed()` 为假直接返回；否则在线程中启动 `quote::news::start()` 与 `bridge::ensure_login()`），之后每 200ms 轮询 `Core.startupLoginStatus()`；最短展示 900ms，最长等 15s；全部 `authenticated`/`skipped` 则自动进入主界面，否则提供“重试登录 / 进入主界面”。
   - `autostart_allowed()`：环境变量 `QUANTFALCON_LIVE_AUTOSTART` 为 `0/false/off` 时禁用、为 `1/true/on` 时强制启用；未设置时测试进程内禁用、正式宿主启用。
4. **`App`**（`App.tsx`）挂载后的 `effect`：
   - 标题：`computed` 拼接 `QuantFalcon` + 登录节点名（`Core.activeQuoteNode()` + `Core.pingQuoteNodes(120)`，5 秒节流）+ 当前页面标题（`pageTitle()`）。
   - `loadMenuState().then(syncMonitor)`（读取持久化设置）；`Promise.all([menuState, restoreWatchlist()]).then(openStartPage)`（加载自选后打开起始页）；`restoreSubPaneHeights()`；`restoreLayout()`（`Core.loadDockLayout()` → `parseShellLayout` → 恢复停靠与拖出窗口）；`setTimeout(refreshLiveQuotes, 0)`；若 `Core.quantfalconMarketAutostartAllowed()` 则 `newsReady()`（资讯预登录）。
   - 定时器：每 **500ms**（`REFRESH_MS`）执行 `refreshLiveQuotes()`、`monitorTick()`、`tickClock()`。
   - 快捷键（`keymap.bind`，除注明外都经 `unlocked()` 检查锁屏）：`ctrl+s` 保存页面、`ctrl+w` 切换全屏、`ctrl+alt+o` 截图、`ctrl+alt+k` 锁屏、`f6` 自选、`ctrl+1..5` 切换面板（`quotes` / `kline` / `trade`（仅 `TRADE_ENTRIES`）/ `formula` / `tools`）、`delete`（`when: "notEditing"`，删除选中画线）；已保存页面的自定义快捷键为动态绑定。
5. **`Shell`**：`Toolbar`（`KlineToolbar` + 顶部菜单“板块 / 账户（仅 `TRADE_ENTRIES`）/ 资讯 / 个性化 / 系统工具”）+ 当前工作区面板或“已在独立窗口”占位 + `BottomBar`。根 `View` 同时渲染全局对话框层：`KeyboardWizard`、提示条（`flashNotice`，5 秒）、`IndicatorDialogs`、`TickAnalysisDialog`、`NewsWindows`、`AlertDialogs`、`SystemDialogs`（含 `LockScreen`）、`PersonalDialogs`；锁屏时以 `LockScreen` 替代 `Shell`。
6. **停靠与窗口**（`src/dock-layout.ts` + `App.tsx`）：
   - 面板 `PanelId = quotes | kline | trade | formula | tools`，标签在 `PANEL_LABEL`（自选行情 / K线主图 / 交易面板 / 公式 / 工具）。
   - 默认布局：左侧 `quotes`（760px，可折叠）、中间 `tabs[kline, formula]`、底部 `tabs[trade, tools]`（280px）。
   - 布局持久化为 `ShellLayoutV1 { version: 1, dock, detached }`，Rust `ui_layout::validate` 校验（≤16KB、只允许 5 个面板、`quotes/kline/trade` 必在 dock 或 detached 之一）。
   - 拖出面板 → `Window.open` 创建 `id = panel-<id>`（尺寸见 `panelWindowSize`：quotes 820×720、trade/tools 720×420、其他 960×680）；`kline-copy` 窗口为 K 线副本；对话框窗口 id 为 `quantfalcon-<DialogName>`（`src/menus/state.ts`）。

## 4. 前端状态模型

| 位置 | 职责 | 模式 |
|---|---|---|
| `src/store.ts`（~2100 行） | 全局业务状态与 Core 中枢：工作区、运行状态、行情列表、自选、五档/字段/Tick、K 线历史与窗口、指标、画线、公式、条件单、价格预警、查询状态、实时刷新 | 模块级 `signal`；导出只读访问器 `foo()`（如 `currentWorkspace()`、`quoteRows()`、`klineChartBars()`）与写函数（`setWorkspace()` 等）和动作（`refreshLiveQuotes()`、`loadLocalHistory()`、`addDraftToWatchlist()` 等） |
| `src/pages/kline-chart-state.ts` | K 线面板 UI 开关：页面类型（分时图/K线图/资讯链/F10资料）、叠加/副图/画线工具/坐标/网格等布尔信号、副图高度、周期代码表 `PERIOD_CODE_PERIODS`、图表样式 | 直接 `export const xxx = signal(…)` |
| `src/menus/state.ts` | 持久化设置、已保存页面、起始页、预警/雷达配置、状态栏行情、锁屏标志、对话框开关 `DialogName` | `saved(key, initial, accept)` 封装（`signal` + `Core.loadSetting/saveSetting(JSON)`）；`openDialog(name)`/`closeDialog(name)` 为每个对话框维护独立 signal；`loadMenuState()` 并行加载 |
| `src/pages/trade-store.ts` | 全局提示消息 `notice()` / 5 秒闪现 `flashNotice()`；`setNotice(text)` | signal + 定时器 |
| `src/pages/kline-chart-state.ts` 之外的其他 `*-state` 类模块 | 各页面私有状态写在各自文件顶部的 `signal`（如 `tools-workbench.tsx`、`quote-workbench.tsx`、`alert-dialogs.tsx`） | 需要跨组件共享时才提升到 `store.ts` 或 `state.ts` |
| `src/dock-layout.ts` | 停靠布局默认值、`ShellLayoutV1` 序列化/反序列化与校验（TS 侧防御） | 纯函数 |
| `src/local-settings.ts` | 读取 Rust `local_values.frontend()` 的 JSON（`Core.localSettings()`），带编译期联合类型 `LocalSetting` | 懒加载缓存 `cached` |
| `src/trade-entries.ts` | 交易入口开关 `TRADE_ENTRIES = false` | 常量；不要擅自改 `true` |

其他约定：

- **提示与错误**：操作结果/错误写入页面自己的 note 信号或 `setNotice()`（全局闪现）。`CoreError` 文本常含中文或模块名，直接展示。
- **持久化设置**：`src/menus/state.ts` 的 `saved()` 生成 `{ key, get(), set(next), load() }`，`set` 立即写库；`loadMenuState()` 汇总 `ALL` 列表。键名只能是字母数字下划线（Rust `settings.rs` 校验），存储为 `ui_state` 表 `set:<key>`，值为 JSON 文本（`language` 单独处理）。
- **画线/副图高度/分时天数**：`kline_sub_pane_heights`、`timeshare_days` 走 `Core.loadSubPaneHeights/save…`、`Core.loadTimeshareDays/save…`；停靠布局走 `ui_layout`（`ui_state.dock_layout`）。

## 5. 前端页面地图（`src/`）

### 5.1 工作台（`src/pages/`，大文件按功能拆分）

| 文件（行数概略） | 职责 |
|---|---|
| `quote-workbench.tsx`（~1660） | 行情工作台：自选/板块/期权/排名/筛选等标签页、行情表格虚拟滚动、列宽与排序、行情源与 QuantFalcon 登录面板入口（`openMarketAccess` / `openSourceStatus`） |
| `quote-display.ts` / `quote-columns.ts` / `quote-board.ts` / `board-pages.ts` | 行情显示规则（`quoteText`、精度、红涨绿跌、`—` 空白、限价标记）、列定义与自定义布局、看板订阅窗口与行复用、板块页排序 |
| `quote-option-board.tsx` / `option-chain.tsx` / `option-values.ts` | 期权看板、期权链构造、期权指标计算与显示 |
| `quote-screener.tsx` | 条件选股/选期货（调用 `Core.screen*`、`Core.indexConstituents`） |
| `kline-workbench.tsx`（~2560） | K 线工作台主文件：多面板画布（主图/副图/分时/Tick/资讯链/F10 切换）、缩放平移、指标与叠加、交互与命中测试、右键菜单与键盘精灵集成 |
| `kline-paint.ts` / `kline-drawings.ts` / `kline-studies.ts` / `kline-swing.ts` | Canvas 绘制（主图/副图/坐标轴/均线等）、画线渲染与命中、叠加指标/公式计算、波段高低点 |
| `kline-chart-menu.tsx` / `kline-toolbar.tsx` / `kline-drawbar.tsx` / `chart-title.tsx` | K 线右键/标题菜单、顶部工具栏、画线工具箱与属性对话框、合约标题 |
| `kline-chart-state.ts` | 见上（K 线 UI 信号与周期代码） |
| `indicator-dialogs.tsx` | 指标选择/参数/叠加/公式相关对话框（约 1180 行） |
| `formula-workbench.tsx`（薄入口）/ `formula-functions.ts` / `formula-icons.ts` | 公式工作台：公式编辑器、函数表、图标资源映射 |
| `index-contribution.tsx` | 指数成分贡献度表 |
| `timeshare-chart.tsx` / `timeshare-geom.ts` | 分时图渲染与几何（分时格数、夜盘归属、当前分钟截断、均价/结算基准） |
| `tick-chart.tsx` / `tick-trades.ts` / `tick-analysis.tsx` | Tick 图与成交明细（累计量转单笔量、开平/多空判定、切片统计）、Tick 分析对话框 |
| `news-workbench.tsx` / `news-desk.tsx` / `news-desk-data.ts` / `news-format.ts` | 资讯窗口（列表/正文/推送/图表）、资讯工作台（`newsclass.ini` 分类、关键词）、资讯格式与 HTML 转换 |
| `page-bridge.ts` | 内嵌资讯/日历网页与宿主的桥：注入 `BRIDGE_SCRIPT`（`window.__quantfalcon`、桥对象 `quantfalconBridge`），`answerPage` 把 `FTNEWSLIST/FTNEWSDETAIL/...` 转给 `Core.newsReportList/newsFetchArticle/calendarRequest` |
| `f10-workbench.tsx` / `web-workbench.tsx` | F10 资料页（本地目录 `Core.f10Rows/f10Url`）与内嵌网页工作台 |
| `tools-workbench.tsx` | 工具工作台（系统工具 / 个性化 / 数据与导入导出 / 条件单 / 结算单 / 资讯分类）：节点探测、关于、日志、画线管理、预警管理、条件单、结算单解析、资讯分类等 |
| `quantfalcon-market-panel.tsx` | QuantFalcon 行情源面板：登录（`Core.quantfalconMarketAuthenticate*`）、保存/删除凭据、状态与输出查看、订阅 |
| `startup-screen.tsx` | 启动画面（见 §3） |
| `keyboard-wizard.tsx` | 键盘精灵（输入代码/拼音/中文搜索合约、数字周期代码、我的合约命令） |
| `clock.ts` | 状态栏时钟信号与当前 K 线剩余秒数 |
| `trade-workbench.tsx` / `trade-store.ts` | 交易面板占位（真实交易关闭）与全局提示 |

### 5.2 菜单与对话框（`src/menus/`）

| 文件 | 职责 |
|---|---|
| `menus.tsx` | 顶部菜单数据：`boardItems`（板块）、`newsItems`（资讯）、`personalItems`（个性化）、`systemItems`（系统工具）、`takeScreenshot`、`toggleFullScreen` |
| `state.ts` | 持久化设置与 `DialogName` 对话框开关（见 §4） |
| `pages.ts` | 已保存页面：`openPage`/`applyView`/`savePage`/`restorePage`/`openStartPage`，内建固定页 `FIXED_PAGES = ["我的合约", "期权主力合约"]` |
| `page-tabs.tsx` | 底部页面标签栏 `BottomBar` |
| `monitor.ts` | `syncMonitor` 与 500ms 的 `monitorTick`：驱动预警/雷达规则评估与记录 |
| `alert-engine.ts` | 纯函数预警/雷达规则引擎（规则类型、触发模式 `once/repeat/always`、两次采样确认、涨停封板等），不读行情，配套 `alert-engine.test.ts` |
| `alert-dialogs.tsx` | 批量预警、市场雷达及其列表/记录对话框 |
| `personal-dialogs.tsx` | 个性化设置对话框（选项 `options`、栏目布局、快捷方式等） |
| `system-dialogs.tsx` | 系统工具类对话框 + `LockScreen`（锁屏）与 `lockScreen()` |
| `menu-dialog.tsx` | 对话框通用窗口壳（打开时存在） |

### 5.3 共享控件（`src/ui/`）

- `localized.tsx`：`Text`、`Canvas` 包装 `nsh` 实现，子文本和 `fillText/strokeText/measureText` 自动经 `tr()` 翻译；`Text raw` 跳过翻译。
- `button.tsx`、`input.tsx`、`textarea.tsx`、`tabs.tsx`、`badge.tsx`、`empty.tsx`、`loading.tsx`、`separator.tsx`、`data-table.tsx`（`QuoteTable`，导出 `DataTableColumn` 类型）、`code-area.tsx`（带行号编辑器）、`toolbar-icon.tsx`、`toolbar-label.tsx`、`top-menu.tsx`（带子菜单/复选/快捷键提示的顶部菜单）、`dialog-kit.tsx`（经典浅色弹窗套件：`Dialog`、`Btn`、`Label`、`Check`、`Field`、`Choice`、`ListTable` 等）。

### 5.4 纯逻辑与基础模块（`src/*.ts`）

| 文件 | 职责 |
|---|---|
| `chart-geom.ts` | 价格↔Y 坐标、K 线分带索引、按最小变动价位吸附、Y 轴范围（忽略未使用锚点） |
| `drawing-shapes.ts` | 画线在绘图区像素坐标下的路径生成与命中测试（绘制与命中共享路径） |
| `dock-layout.ts` | 停靠布局类型/校验/序列化 |
| `i18n/index.ts` | `language` 信号、`LANGUAGES`（10 种界面语言）、`tr()` 精确/模板/装饰/复合句/分词/合约名/数量翻译与缓存（>5000 清空）、`acceptLanguage`、`compactChinese()` |
| `i18n/*.ts`、`i18n/*-market.ts` | 各语言界面词典与市场/品种/单位目录词条；源语言为代码中的简体中文 |
| `i18n/brand.ts` | 依据本地 `BRAND_RULES` 对动态文本做品牌替换（`brandText`），配 `BRAND_TEST_DATA` 供 `App.brand.test.tsx` 验证 |
| `local-settings.ts`、`trade-entries.ts` | 见 §4 |

## 6. Rust 原生层（`ext/quantfalcon-native/`）

### 6.1 构建配置

- `Cargo.toml`：`name = "quantfalcon-native"`，`version = "0.1.0"`，`edition = "2024"`，`publish = false`，独立 `[workspace]`。依赖：`nsh-core = "0.10.1"`、`nsh-base = { version = "0.10.1", default-features = false }`、`rusqlite = { version = "0.32.1", features = ["bundled"] }`、`encoding_rs = "0.8.44"`、`serde_json = "1.0.140"`、`ureq = { version = "3.5.2", default-features = false, features = ["native-tls-no-default"] }`；Windows 专属 `windows-sys = "0.61.2"`（凭据、系统信息、线程、媒体、窗口/输入法/DPI、网络接口等 feature）。
- 代码全部同步风格（`std::thread` + `mpsc` + `Mutex`/`LazyLock`/`Atomic*`），本 crate 不直接依赖 tokio；`pub async fn` 只是 NSH 门面，内部用 `blocking(...)`。
- `build.rs`：见 §8。

### 6.2 模块地图

| 分组 | 模块 | 职责 |
|---|---|---|
| 门面 | `lib.rs` | `Core`（`#[module]`）+ 全部 DTO + `pub mod live_probe`（给 `examples/` 用的探针导出）+ `include!` 生成的 `local_data.rs` / `local_values.rs` |
| 错误/日志 | `error.rs`、`log.rs`、`diag.rs` | `CoreError`（`NotImplemented` / `InvalidInput` / `NotConnected` / `LiveTradingDisabled` / `Storage`）；内存日志环（`log::write(Level, target, msg)`，UI 取最近 200 条）；节点 ping 与关于信息 |
| 行情会话 | `quote.rs`、`quote/live.rs`（~3900 行）、`quote/autologin.rs`、`quote/request.rs`、`quote/response.rs`、`quote/state.rs`、`quote/transport.rs`、`quote/channel.rs`、`quote/fingerprint.rs`、`quote/news.rs`（~1330 行）、`quote/tas.rs`、`quote/calendar.rs`、`quote/option.rs`、`quote/md5.rs`、`quote/kaiping.rs`、`quote/packet47.rs`、`quote/packet05.rs`、`quote/consumption.rs`、`quote/reassembly.rs`、`quote/compression.rs`、`quote/cache.rs`、`quote/public/*` | 8206 行情主会话（通道 0/1/2 期权/4 TAS、`LivePhase` 状态机、登录请求、1s 心跳、私有组件或公开失败关闭桩）、自选行情缓存与 `quote::snapshot()`、已保存登录（`Userinfo.dat`/`config.ini`/`PassWord.ini`，密码内存零化）、机器指纹/时间令牌、8213 资讯客户端（`NewsServer.ini`，E6 登录帧、推送分类）、8211 TAS（`TASServer.ini`）、日历请求、期权数据、`0x47`/`0x8000` 帧解析与重组、`0x47` 命名行情覆盖、未命名缓存 |
| 传输层 | `transport/*` | 独立 TCP 传输（会话、通道、通道管理器、帧边界/队列、发送队列、端点策略、历史帧路由到分时模块、事件）；与 `quote/transport.rs` 相互独立，测试只用回环地址 |
| 市场/查询 | `market/mod.rs`、`market/quantfalcon/*`（`adapter`、`auth`、`bridge`、`credentials`、`data`、`mock`）、`market/query.rs`、`market/query/{bridge,directory,historical_provider}`、`market/domain.rs`、`market/domain/{admission,values}`、`market/kline_network.rs`、`market/minute*.rs`、`market/trading_session.rs` | 市场目录（`MenuFloder.ini` 分组）；QuantFalcon 行情访问状态机与桥（`QuantFalconMarketStatusDto/OutputDto`、订阅、确保看板、凭据仅存 Windows 凭据管理器，口令永不返回）；统一只读查询门面 `market_query_*`（`QueryErrorCode`、代际/取消/来源标注）与 `HistoricalProvider`（只读本地 SQLite / `.dat` / 分时快照）；领域值类型与准入校验；K 线/分时网络响应解析（`kline_network`）、分时缓存/仓库/解析/分段；交易时段 |
| 历史与图表数据 | `historical_data.rs`、`kline.rs`、`indicator.rs`、`chart.rs`、`session_time.rs`、`trade_calendar.rs`、`holiday.rs`、`expire.rs` | 本地 `.dat` 历史（日线 37 字节记录；分钟/小时文件 u32 计数 + 36 字节记录；小端）与历史 Tick；K 线周期名与取数（SQLite 缓存 → 确认的 `.dat`，未解码失败关闭）；指标计算；图表状态占位；交易时段/交易日历；节假日（`sys/holiday.json`，`ISNEARHOLIDAY`）；到期日（`lastdate.json` / `lastdate.ini`） |
| 目录与搜索 | `code_table.rs`（~1480 行）、`quote_board.rs`（~2930 行）、`local_catalog.rs`、`pinyin.rs`、`pinyin_data.rs`、`line_names.rs`、`news_catalog.rs` | 本地 CodeTable 解码与合约查询（含板块/行业/期权/主力/相关合约）；报价板目录（`ClassPlate.ini`、`行业分类.json`、`UnitInfo.json`、`Related.ini`、`optionMarket.ini`、`MarketEName.ini` 等）；F10 本地目录；拼音首字母与多音字；线型名称；`newsclass.ini` 资讯分类 |
| 公式与筛选 | `formula.rs`（~4580 行）、`formula_ext.rs`、`builtin_formulas.rs`、`formula_library.rs`、`screener.rs` | Mai 语言子集解释执行（赋值 `:=`/`:`；只读本地 K 线；实时行情字段、结算价、均价一律拒绝）；`funcDes.json` 扩展函数；内建公式；公式库（`formula/*.XTRD` 安装库 + 应用数据目录的用户副本、`CommonIndex.ini`、备份/恢复/导入/导出，云端备份保持关闭）；条件选股/选期货与指数成分 |
| 画线/预警/条件单 | `drawings.rs`（~1330 行）、`price_warning.rs`、`local_condition.rs` | 画线以**数据坐标** `(time_unix, price)` 存 SQLite，按合约读写，多种图形（水平线/趋势线/射线/平行线/线段/标注/波浪尺/三角形/矩形/椭圆等），价格计算为纯函数；本地价格预警（`等待行情` 直到有真实价）；本地条件单草案（只存本机、不参与撮合、不对实时价求值） |
| 存储/设置 | `storage.rs`（~1070 行）、`settings.rs`、`ui_layout.rs` | SQLite（`quantfalcon.sqlite`，在 `nsh_core::data_dir()` 下）表：`watchlist`、`ticks`、`bars`、`drawings`、`local_conditions`、`price_warnings`、`ui_state`；DB 不可用时的内存回退；界面设置 `set:<key>`、导出/导入备份（format `quantfalcon-settings`、`version: 1`）；停靠布局校验（≤16KB、5 面板、必需 3 面板） |
| 交易边界 | `trading.rs`、`order.rs`、`position.rs`、`risk.rs`、`account.rs`、`condition_order.rs`、`configuration.rs`、`chart.rs`、`network.rs` | 默认 `Paper` 会话；`login_live` 拒绝（`LiveTradingDisabled`）；下单/持仓/风控/条件单均失败关闭；`account.rs` 汇总账户侧入口：`positions/evaluate_risk/list_condition_orders` 当前返回 `not_implemented`，`network_status` → `disconnected`、`chart_status` → `local candles`，`replace_watchlist` 规范化并保存自选（去重、上限 500），`AppConfig { theme, paper_trading: true }`；小文件是占位/再导出模块 |
| 其他 | `startup.rs`、`ui_layout.rs`、`info_chain.rs`、`bill_analysis.rs`、`channel0.rs`、`dynamic_quote.rs`、`tick_book.rs` | 启动期并行登录与状态汇总；布局校验；资讯链（0x1006/0x1007：合约数据、席位、共识、供需、事件库、相关新闻）；结算单解析（按 `BillAnalysis/configure.ini` 的 `[BILL_CONFIGURE]` 关键词识别成交/持仓/资金表，未识别的行不填模拟数据，支持文本与 HTML 账单）；通道 0 帧队列与本地轮询（`QUEUE_CAP=0xbb8`、50ms、`0x8000` 帧交 `dynamic_quote`）；未命名 5 字节快照字段（`RECORD_LEN=5`、五档上限 40）；Tick 图五档簿 |
| 打包资源 | `formula/`、`sound/`、`examples/` | 随包公式库 `.XTRD`（按分类目录：其他、K线形态、趋势分析、摆动分析、编写示例、量仓分析）；提示音 `warn.wav` 等（`Core.sounds()/playSound()`）；手动探针示例（可连真实行情/资讯服务器做只读诊断，**不要放进自动化测试**） |

> 说明：部分模块带 `#[allow(dead_code)]` 或“独立模块”注释（如 `quote/transport.rs`、`transport/`、`market/minute_*`、`market/domain`），它们是为后续阶段准备并配有单测的独立实现，当前 UI 主路径未必调用。不要因为“未使用”就删除。

## 7. 数据流

### 7.1 实时行情（8206 等）

1. 启动登录（`startup::start` / `bridge::ensure_login`）或前端 500ms 轮询 `refreshLiveQuotes()` 触发 `Core.quantfalconMarketEnsureLogin()`。已有保存凭据时通过 `quote::autologin::load_saved_login(default_install_dir())` 读取（安装目录取 `local_values::PATH` = `QuantFalcon`，可用 `QUANTFALCON_HOME` 覆盖）；凭据也可保存到 Windows 凭据管理器（`market/quantfalcon/credentials.rs`，条目名来自 `VALUE_APP_MARKETDATA_USERCREDENTIAL`，默认 `QuantFalcon/MarketData/UserCredential`，`CredWriteW/CredReadW`，读取后口令内存零化）。
2. 认证后 `Core.quantfalconMarketEnsureBoard(symbols)` 订阅当前行情板（`live::BOARD_SUBSCRIBE_LIMIT = 200`），状态由 `QuantFalconMarketStatusDto` 暴露（`authenticated`、`error`、`subscriptions`、`outputs` 等）。
3. `quote/live.rs` 后台线程：管理多通道（0 主行情、1 第二通道、2 期权、4 TAS）连接与 `LivePhase`；每 1s 发送心跳帧；收帧后经重组器与 `packet47`（`0x47` 命名行情字段）/`consumption`（`0x8000` 帧）解析，写入 `quantfalcon::bridge` 的实时行情缓存与 `dynamic_quote`（`0xc8..=0xdb` 五档记录、快照字段）。
4. 前端 `refreshFromCore()` 读取 `Core.quoteRows()`（行情行由 `quote::snapshot()` + `code_table` 元数据 + 实时命名行情叠加），以及 `Core.depthRows(symbol)` / `quoteFields` / `fiveLevelSlots` / `tickRows`。K 线工作区下还会合并最新 K 线（`marketRefreshLiveDayChart`）、增量拉取（`marketRequestRecentKlines`，≥3s 节流）、刷新分时、侧边 Tick，并在登录后按需重载历史。
5. 未连接时 `quoteRows` 的价格字段为空字符串，UI 显示 `—` / `----`；`quote::connect()` 仍为失败关闭。

### 7.2 K 线历史（本地优先 + 实时补齐）

- 前端：`store.loadLocalHistory()` 等调用 `Core.marketQueryLocalHistory(symbol, period, from, to, requestId)` → `LocalHistoryDto { query, bars, indicators }`，一次取回查询状态、K 线与指标；`Core.loadHistory/historyRows/chartBars/chartIndicators` 等为早期接口仍在。实时最新页由 `Core.marketRequestLiveKlines / marketRequestRecentKlines / marketRequestOlderKlines`（经认证 8206 会话分页）与 `marketRefreshLiveDayChart`（用最新报价合成当前根）提供；`clearLiveChartSeries` 清空实时序列缓存。
- Rust：`market/query.rs` 汇总多个只读来源（本地 SQLite `bars` 缓存、`historical_data` 读取确认格式的 `.dat` 文件、分时快照）；`market/query/historical_provider.rs` 是具体执行器；`market/kline_network.rs` 解析 8206 返回的日线/分钟线响应；`kline.rs` 定义周期（`日线/周线/月线`、分钟族、`Tick`、`分时` 等中文周期名）与失败关闭规则。缺失周期返回 `NoData`/错误说明，不用空数组冒充有数据。
- 指标：`indicator.rs` 计算（MA/EMA/BOLL/MACD/RSI/KDJ/ATR/CCI 等常见指标），公式指标走 `formula.rs`（`Core.run_formula*`、`chart_indicators`、`tick_*`）；前端 `kline-studies.ts` 组合叠加公式与副图公式。

### 7.3 分时与 Tick

- 分时：`market/minute*.rs`（网络响应、缓存、记录、解析、仓库、分段、交易时段）与 `session_time.rs`；`Core.marketRequestLiveTimeshare / marketRequestLiveTicks / marketRequestSessionTicks`、`load_timeshare_days/save_timeshare_days`；前端 `timeshare-geom.ts`（格数、夜盘归属、当前分钟、均线/结算基准）与 `timeshare-chart.tsx`。
- Tick：`historical_data.rs` 历史 Tick、`tick_book.rs` Tick 图五档簿（历史携带与实时记录，只用服务器实际数据）；前端 `tick-trades.ts`（累计量转单笔、开平判定、切片与价格分布）与 `tick-chart.tsx`、`tick-analysis.tsx`。

### 7.4 资讯、资讯链、F10

- `quote/news.rs`：8213 资讯服务器节点来自安装目录 `NewsServer.ini` 的 `CEI_Addr*`；登录帧 `0x3a 0xe6`、推送 `0xd002`、列表/正文请求（`news_fetch_list`、`news_search`、`news_fetch_article`、`news_report_list`）、心跳 keepalive；`NewsPhase` 状态机；后台线程。
- `info_chain.rs`：资讯链页面数据（0x1006 合约资料、0x1007 事件库，席位/共识/供需等）；`news_catalog.rs` 解析 `newsclass.ini` 分类。
- 内嵌网页（日历、分析师报告）通过 `src/pages/page-bridge.ts` 注入的桥脚本与宿主通信，后端是 `Core.calendarRequest/calendarRenewals/newsReportList/newsFetchArticle`。
- F10：`local_catalog.rs` 从安装目录读本地目录，缺失行保持 `—`（F9 序列值本地未存储）；`Core.f10_rows/f10_url`。

### 7.5 公式与指标

- `formula.rs`：Mai 语言子集解析与执行，输入是 K 线序列（`HistoryBar`/Tick），输出 `FormulaLineDto`（样式、颜色、线段、标签等）。规则：只读本地 K 线；**实时行情字段、结算价、均价一律拒绝**（返回错误，不伪造）。`formula_ext.rs` 实现 `funcDes.json` 描述的函数（如 `EMA_EXT`、`REF_EXT`，参数与说明来自 `local_values`）。`builtin_formulas.rs` 内建公式。
- `formula_library.rs`：安装目录 `formula/` 下的 `.XTRD`（GBK 编码）为系统库；用户编辑保存到应用数据目录（`runtime_dir()/Formula`），`Order.ini`、`CommonIndex.ini` 同目录；自建分组可新建、改名、排序、删除，六个系统分组和“自编”只能排序；`formula_archive.rs` 负责 `.XTRD` / zip 的导入、导出、备份、恢复，恢复为合并，不删除现有公式；`cloudBackupFormulaLibrary` 始终报未开放。`Core.formula_*` 方法暴露给公式工作台与 `kline-studies.ts`。

### 7.6 画线与图形

- 存储：`drawings.rs` 以数据坐标 `(time_unix, price)` 存 SQLite `drawings` 表（`id, symbol, kind, price, price2, time_unix, time_unix2` + 迁移字段），按合约 `list_drawings/add_*/update_drawing_props/move_drawing/remove_drawing/clear_drawings`；`Core.all_drawings()` 给管理界面。
- 坐标/路径：`src/chart-geom.ts` 做价格↔像素与分带吸附（价格按最小变动价位 `minPrice` 吸附）；`src/drawing-shapes.ts` 生成路径并做点选命中（线段本体命中、射线虚线、拖动按整根 K 线并夹在已加载范围）；`kline-paint.ts` 负责 Canvas 实际绘制（像素对齐发丝线、主图两条价格线等）；`kline-workbench.tsx` 管工具状态与交互；`kline-drawbar.tsx` 工具箱/属性/管理/颜色对话框；`src/store.ts` 管预览状态（`drawingPreview`）与选中 id。
- 纯计算在 Rust 侧（`Core.trend_price/parallel_second_price/triangle_price/regression_price/shape_price/fan_price/period_marks/drawing_levels` 等）与 TS 侧（`chart-geom.ts`）均有单测。

### 7.7 预警与雷达

- `src/menus/alert-engine.ts`：纯规则（`RuleKind` 17 种：价格上下限、触及涨跌板、新高新低、涨跌幅、速涨速跌、大单、封板/开板；`TriggerMode` once/repeat/always；涉及两采样比较的规则首采样不成立；大单默认阈值为持仓量千分之一）。配 `alert-engine.test.ts`。
- `src/menus/monitor.ts`：每次 500ms tick 把行情样本喂给引擎，记录触发（`alertRecords`、`radarRecords`、`runDays` 按日累计保留一周）。
- `price_warning.rs` + `Core.local_price_warnings/add_price_warning/remove_price_warning/evaluate_price_warnings`：本地价格预警存 SQLite，无真实价格时状态保持 `等待行情`；触发时 `Core.playSound("warn.wav")` + 提示。
- 条件单 `local_condition.rs`：只作本地草案存储与列表，不对实时价求值（`evaluate_local_conditions` 明确未实现/失败关闭）。

### 7.8 存储与设置

- 数据库：`nsh_core::data_dir()/quantfalcon.sqlite`（文件名来自 `local_values::VALUE_APP_SQLITE`）。首次打开执行 `CREATE TABLE IF NOT EXISTS …`；`PRAGMA foreign_keys = ON`；`migrate_drawings` 等迁移为幂等。表结构（`storage.rs`）：
  - `watchlist(symbol PK, sort_order, added_unix)`
  - `ticks(symbol, time_unix_ms, price, volume, side, PK(symbol, time_unix_ms, price, volume))`
  - `ui_state(key PK, value)` —— 停靠布局 `dock_layout`、副图高度 `kline_sub_pane_heights`、分时天数 `timeshare_days`、界面设置 `set:<key>`
  - `bars(symbol, period, time_unix, open, high, low, close, volume, open_interest, PK(symbol, period, time_unix))`
  - `drawings(id AUTOINCREMENT, symbol, kind, price, price2, time_unix, time_unix2, …)`，`migrate_drawings` 追加 `price3`、`time_unix3`、`text`、`color` 等字段
  - `local_conditions(id, symbol, side, compare, trigger_price, quantity, status)`
  - `price_warnings(id, symbol, compare, trigger_price, status, triggered_price)`

  没有可用目录时大部分接口退回内存存储（自选在内存 `memory_watchlist`，布局在 `memory_layout`）。
- 界面设置：`settings.rs` 校验键名（非空、`[A-Za-z0-9_]+`），值存 `ui_state` 表 `set:<key>`；`Core.loadSetting/saveSetting`；`export_settings/import_settings` 生成/校验 `format = "quantfalcon-settings"`、`version = 1` 的 JSON 备份（含所选表 dump）；`clean_cache(table)` 只允许白名单 `bars`、`ticks`。
- 启动加载的前端设置（`menus/state.ts`）：`alerts`、`alert_records`、`radars`、`radar_records`、`status_quotes`、`pages`、`start_page`、`run_days`、`options`、`draw_tools`、`locked_drawings`、`toolbar_buttons`、`indicator_params`、`ma_algorithm`、`quote_column_layouts`、`language`。
- 凭据：仅 Windows 凭据管理器（条目名来自 `VALUE_APP_MARKETDATA_USERCREDENTIAL`，默认 `QuantFalcon/MarketData/UserCredential`，由 `market/quantfalcon/credentials.rs` 管理）与本地 QuantFalcon 安装目录中已有登录文件；任何接口都不回传口令。

## 8. 构建期开关与私有组件（`build.rs`）

`build.rs` 做两件事：生成 `local_values.rs` / `local_data.rs`，并设置三个 `cfg`：

| cfg | 触发条件 | 效果 |
|---|---|---|
| `quantfalcon_private_login` | `ext/quantfalcon-native/private/` 下 11 个文件（`request.rs`、`news_login.rs`、`tas_login.rs`、`credentials.rs`、`defaults.rs`、`channel1.rs`、`channel1_test1.rs`、`credentials_test1.rs`、`defaults_test1.rs`、`news_login_test1.rs`、`tas_login_test1.rs`）**全部**存在 | 使用私有登录实现（`include!("../../private/…")`）。**部分存在**会在构建期 `panic!("The local private login component is incomplete. Restore all private files.")`。缺失时使用 `quote/public/*` 的公开桩：登录请求构造返回错误（`RequestUnavailable::LocalImplementationMissing` 或 `"本地登录组件不可用"`），凭据/摘要辅助函数返回空或 `None`，整体失败关闭 |
| `quantfalcon_local_data` | `../../private/historical_timeshare/` 下 6 个 `.bin` 夹具全部存在 | `local_fixture!("文件名")` 宏嵌入真实字节；否则宏返回空 `&[]`，依赖夹具的测试自动跳过或退化为无数据断言 |
| `quantfalcon_local_settings` | `ext/quantfalcon-native/private/local_values.txt` 存在 | 以该文件（每行 `KEY\tVALUE`）覆盖默认值；文件存在时**必须包含全部默认键**，否则构建期 panic |

- `local_values`：所有“本地化/可替换”常量（目录名 `QuantFalcon`、SQLite 名、设置备份格式、字体/品牌规则 `BRAND_RULES`、`BRAND_TEST_DATA`、`WEB_NAVIGATION`、`URL_2..16`、公式扩展名与说明 `EMA_DESC…`、`ENV_*` 环境变量名等）。`frontend()` 列出需要暴露给 TSX 的键，由 `Core.localSettings()` 序列化为 JSON。
- 环境变量覆盖示例：`QUANTFALCON_HOME`（安装根目录）、`QUANTFALCON_LIVE_AUTOSTART`（启动自动登录开关）、`QUANTFALCON_QUOTE_ADDR`、`QUANTFALCON_DATA_DIR`、`QUANTFALCON_SYS_DIR`、`QUANTFALCON_HOLIDAY_JSON` 等。
- **AI 注意事项**：不要把 `private/` 加入仓库，不要绕过“缺失即失败关闭”的桩，不要写死某个真实服务器地址或凭据；新增 `local_values` 键时同步 `build.rs` 的 `defaults` 表。

## 9. 主题与视觉

- `theme.json`：同一套值用于 light/dark（应用 `appearance: "dark"`）：`background #000000`、`foreground #d8d800`、`card #000000`、`popover #1c1c1c`、`primary #303030`、`secondary #202020`、`muted #101010`、`muted-foreground #00c8c8`、`accent #303030`、`destructive #ff3030`、`border #303030`、`ring #ffff00`、`up #ff3030`（红涨）、`down #00d000`（绿跌）、`warn #d8d800`；`radius` / `radius-lg` 目前为 `0px`。
- `DESIGN.md` 记录设计标准：红涨绿跌、行情未接入时价格栏不着色、K 线蜡烛同色系；圆角标准 6pt/8pt（与 `theme.json` 当前 0px 存在差异，改动圆角前先确认）；控件 24–32pt、表格行 30pt；减少动态效果时 Tabs 指示条立即就位；文案要求“未接入/未实现”，不把空白写成 0。
- 现状是两套视觉并存：共享控件（`src/ui/button.tsx`、`tabs.tsx`、`input.tsx`、`badge.tsx` 等）使用主题 token（`bg-background`、`text-foreground`、`text-muted-foreground`、`text-up`、`text-down`、`border-border`、`bg-primary`、`rounded-(--radius)`）；而经典弹窗套件（`src/ui/dialog-kit.tsx`、`top-menu.tsx`）、部分菜单/启动页与图表沿用参考客户端的固定色（浅色 `#f0f0f0`、`#0078d4` 及深色 `#23262a`、`#d8d800` 等）。修改时保持所在区域的既有风格，不要全局换肤。

## 10. 测试地图

### 10.1 前端端到端测试（根目录 `App.*.test.tsx`，共 17 个文件）

统一模式：`import { expect, open, test } from "nsh/test"`；`const app = await open("./App.tsx", { width: 1280, height: 900, platform: "windows" })`；用 `app.waitFor("文本或选择器")`、`app.press("标签")`、`app.type("label:自选代码", "rb2701")`、`app.scroll("label:行情列表", 2800)`；断言 `app.texts()`、`app.layout("text:…")`。选择器支持文本、`label:`、`role:`、`id:`、`text:` 以及 `>>` 链式。

| 文件 | 覆盖重点 |
|---|---|
| `App.test.tsx` | 主界面外壳、行情板/期权/自选、表格表头固定、工作区切换不出假 K 线 |
| `App.brand.test.tsx` | 品牌替换（`BRAND_TEST_DATA` / `BRAND_RULES`）、帮助与在线客服隐藏 |
| `App.columns.test.tsx` | 行情列排序（数值+单位、缺失值靠后）、列宽/移动/隐藏记忆、长股票列表整体排序 |
| `App.kline-chart.test.tsx` | 标题菜单切换各自窗格指标、主图两条价格线 |
| `App.kline-draw.test.tsx` | 画趋势线并调整持仓副图高度；F12 画线工具箱、数字周期代码、各类对话框 |
| `App.kline-parity.test.tsx` | K 线右键菜单项与子菜单、指标参数/叠加对话框、Tick 专属菜单 |
| `App.language.test.tsx` | 系统工具切换中英文，并列出全部界面语言 |
| `src/i18n/catalog.test.ts` | 非源语言词典键集、占位符与抽样翻译 |
| `App.menus.test.tsx` | 水平线删除与画线管理、页面保存/还原/设为起始页、快捷键与工具栏菜单 |
| `App.parity.test.tsx` | 各工作区基线：走关键路径并等待关键文本，同时 `app.screenshot("testdata/ui-parity/rebuild/…")` 留图（host 侧写入，headless 无真实平台时忽略截图错误）；覆盖 shell 行情、K 线 j2701 日线、分时、formula、tools |
| `App.quantfalcon-market.test.tsx` | QuantFalcon 行情面板：登录前状态、本地空行情 |
| `App.quote-panel.test.tsx` | 行情面板标签页、统计窗口 |
| `App.r1c.test.tsx` | R1-C 统一查询：行情页空价与来源状态、J2701 日线、历史分时 4 日 347 点、无数据 `NoData`、关闭 HistoricalProvider、切页不订阅、非法日期范围报错 |
| `App.restore-check.test.tsx` | 恢复检查：显示持仓量/F10、无交易入口 |
| `App.screener.test.tsx` | 选股/选期货、指数成分贡献表 |
| `App.startup.test.tsx` | 启动页：自动登录禁用时直接进、手动进入、等待全部会话、失败重试、超时 |
| `App.timeshare.test.tsx` / `App.wizard.test.tsx` | 多日分时图；键盘精灵（拼音/中文/数字周期/我的合约/失焦隐藏） |

### 10.2 前端纯逻辑单测（`src/**/*.test.ts`）

`chart-geom`、`drawing-shapes`、`menus/alert-engine`、`pages/{kline-paint,kline-swing,news-format,quote-board,quote-display,tick-chart,tick-trades,timeshare-geom}`（以及 `news-desk-data`）。这些测试不打开应用，直接 `import { expect, test } from "nsh/test"` 调纯函数，运行很快，适合大规模回归。

### 10.3 Rust 单元测试

- 约 449 处 `#[test]`，分布在 ~75 个文件的 `#[cfg(test)] mod tests` 或独立 `tests.rs`（`market/domain/tests.rs`、`market/query/tests.rs`、`market/query/historical_provider/tests.rs`、`market/quantfalcon/tests.rs`、`transport/*_tests.rs`、`drawings.rs`、`formula.rs` 等）。
- 约定：纯函数与协议解析用内联构造字节/JSON；涉及全局 SQLite 状态的测试先 `let _guard = storage::test_guard();`；socket 测试只用回环 `127.0.0.1` 且注明 `TestData`；依赖本机安装目录真实文件的断言用 `if path.is_file() { … }` 或 `cfg(quantfalcon_local_data)` 守卫。
- 运行：`cargo test --manifest-path ext/quantfalcon-native/Cargo.toml`（当前基线 393 passed / 3 failed / 6 ignored，见 AGENTS.md §2）。

## 11. 关键常量与约定速查

- 刷新周期：`REFRESH_MS = 500`（App 主循环）；启动页轮询 200ms、最短 900ms、超时 15000ms；启动页 splash 与主窗口切换等待 1500ms；提示闪现 5000ms；最近 K 线轮询节流 3000ms；节点名查询节流 5000ms。
- 板容量：`BOARD_SUBSCRIBE_LIMIT = 200`（Rust 实时会话），前端 `LIVE_BOARD_LIMIT`、`WATCH_RESERVE` 见 `src/pages/quote-board.ts`（注释要求与原生容量保持同步）。
- 布局：`MAX_LAYOUT_BYTES = 16_384`；`PANELS = ["quotes","kline","trade","formula","tools"]`；`REQUIRED = ["quotes","kline","trade"]`；默认左侧 760、底部 280；副图高度默认 `[168, 188]`、范围 `[72, 420]`。
- 预警：`TRIGGER_LABEL = { once: "触发一次", repeat: "触发多次", always: "持续预警" }`；`OPTION_DEFAULTS`（`src/menus/state.ts`）含 `deleteDrawing: false`、`panSpeed: "1"` 等默认选项。
- 周期：中文周期名就是数据键（`Tick`、`1分钟`、`3分钟`、`5分钟`、`10分钟`、`15分钟`、`30分钟`、`60分钟`、`3小时`、`日线`、`周线`、`月线`、`15秒`、`30秒` 等，见 `kline-chart-state.ts` 的 `PERIOD_CODE_PERIODS` 与 `kline.rs`）。
- 空白占位：前端 `—`（`quoteBlank`）与 `----`；Rust DTO 用空字符串 `""`；`Option`/`None` 不得转换为 `0`。
