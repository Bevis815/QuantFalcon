# QuantFalcon 编码规范与任务手册

> 本文是 [AGENTS.md](../AGENTS.md) 的深度补充：先读 AGENTS.md §3“红线”和 §4“架构速记”，再按任务查阅本文对应章节。
> 规范以现有代码事实为准——本文总结的是仓库已经在用的写法。与其发明新风格，不如模仿相邻文件的写法。

## 0. 总则

1. **先读后写**：改一个函数前先看同文件的相邻代码与调用方（`grep` 导出名），沿用该模块已有的模式、错误文案风格与注释语言。
2. **最小改动**：只做任务要求的事。不顺手重构、不改名、不格式化无关代码、不加用不到的抽象与配置。三行重复代码好过一个错误抽象。
3. **失败关闭，不造数据**：缺数据 → 空字符串 / `—` / “未接入 / 未实现” / `CoreError`；不要 0、随机数、演示行情、演示成交。这是整个项目的核心不变量，也是大量测试在断言的事情。
4. **不留半成品**：没实现的能力明确返回 `not_implemented` / `not_connected`，或在界面写明未接入；不要把功能入口挂上去却什么都不做。
5. **注释写“为什么”**：只在约束不明显时写（如 `// NSH: onPanelDropOutside leaves the dock layout unchanged until the app removes the panel after opening the new window.`、`// Keep this in sync with the native live session's board capacity.`）。不写复述代码的注释，不写任务/PR 相关注释，不写 TODO/FIXME（仓库当前为 0）。
6. **文档注释是接口的一部分**：对 TSX 暴露的 Rust `pub` 项必须写 `///`（会变成 `.d.ts` 的 JSDoc，缺失会被 `nsh check` 警告）；Rust 模块顶部写 `//!` 说明职责与失败关闭边界。
7. **语言**：代码注释以英文为主；DTO 字段名是协议/业务术语（中英混合均可）；错误文案与用户可见字符串可以是中文（多数 `CoreError::invalid` 与界面文案是中文）；界面译文由 `src/i18n/` 下十种语言词典提供，细则见 [I18N.md](I18N.md)。

## 1. TypeScript / TSX 规范

### 1.1 文件、命名与模块

- 文件名 kebab-case：`quote-workbench.tsx`、`kline-chart-state.ts`、`drawing-shapes.test.ts`；根目录端到端测试为 `App.<主题>.test.tsx`。
- 组件用 PascalCase 函数，props 用内联对象类型；没有 class 组件；没有 `export default`；没有 `as any` / `@ts-ignore` / `@ts-expect-error`（仓库当前为 0——不要引入）。
- 类型放在使用处附近或 `.ts` 模块中导出；跨文件类型用 `import type { … }` 或 `import { type X }`。
- 常量：模块级固定值用 `UPPER_SNAKE_CASE`（`REFRESH_MS`、`BUILD_MARGIN`、`FIXED_PAGES`），业务枚举型常量用 camelCase 对象（`OPTION_DEFAULTS`、`RULE_LABEL`）。
- 不使用 `console.log`；`console.warn` 仅用于桥接等不应中断流程的失败（见 `src/pages/page-bridge.ts`）。

### 1.2 状态：signal 模式

共享状态是模块级 `signal`。推荐写法（与 `src/store.ts`、`src/pages/tools-workbench.tsx` 一致）：

```ts
const note = signal("点击下方按钮探测行情配置文件中的 8206 行情节点（TCP 建连耗时）。");
const rows = signal<QuoteNodePingDto[]>([]);

export const toolsStatus = () => note();
export function setToolsNote(next: string) { note.set(next); }
```

- `store.ts` 中的**只读访问器**统一命名为名词/疑问短语 `foo()`（`quoteRows()`、`klineChartBars()`、`currentWorkspace()`），写函数 `setFoo()`，动作是动词短语（`refreshLiveQuotes()`、`loadLocalHistory()`、`addDraftToWatchlist()`）。
- 派生值用 `computed`；多处信号更新需要原子生效时用 `batch(() => { … })`；读取但不希望建立依赖时用 `untracked`。
- `effect` 里注册的定时器、监听、快捷键绑定**必须返回清理函数**（`return () => clearInterval(timer)` / `return () => undo.forEach((remove) => remove())`）。
- 持久化设置用 `src/menus/state.ts` 的 `saved(key, initial, accept)` 工厂（`get` / `set` / `load`）；`accept` 负责把 `unknown` 收窄为 `T | null`，不要直接 `as`。新增设置后加入 `ALL` 列表，`loadMenuState()` 才会加载它。
- 对话框开关：`openDialog(name)` / `closeDialog(name)`，`name` 必须是 `DialogName` 联合类型成员；窗口 id 由 `windowId(name)` 统一生成。
- 组件私有、无需共享的小状态可以放在组件函数体内；但仓库里页面级视图状态通常也放模块级 `signal`（如 `toolTab`、`showMarketAccess`）——跟随所在文件的既有做法。
- 不要在渲染体里发 Core 请求或写其他信号；把请求放进按下事件、`effect` 或异步动作函数。

### 1.3 调用原生 `Core`

```ts
// 异步、可能失败：包 try/catch，错误文本写回提示信号
try {
  const rows = await Core.listDrawings(sym);
  drawList.set(rows);
  drawNote.set(`当前合约 ${sym} 本地画线 ${rows.length} 条。`);
} catch (error) {
  drawList.set([]);
  drawNote.set(String(error));
}

// 同步、无失败：直接调用
const authenticated = Core.quantfalconMarketStatus().authenticated;

// 异步：用 sequence 防止过期结果覆盖新结果（store.ts 的 querySequence 模式）
const sequence = querySequence;
const next = await Core.marketRequestRecentKlines(symbol, period);
if (sequence === querySequence) showLiveBars(symbol, next);
```

- `Result<_, CoreError>` 的同步方法失败时**抛异常**，`async` 方法失败时 Promise 拒绝；错误文本来自 `CoreError::Display`（如 `indicator: period must be greater than 0`、`warn: 预警价必须是正数`）。
- 静默吞错的唯一正当理由是明确的“不打断主流程”，且要保留/写上英文原因注释（例：`// 预警评估失败不打断行情刷新`、`// The next poll tries again.`）。
- 500ms 主循环（`refreshLiveQuotes()`、`monitorTick()`、`tickClock()`）里只放轻量同步调用与带节流的异步调用（最近 K 线 3000ms、节点名 5000ms）。
- 新增原生方法见 §4 配方 A。

### 1.4 文案与国际化

- 界面文字一律通过 `src/ui/localized` 的 `Text` / `Canvas` 渲染（自动调用 `tr()`），或对非文本属性显式 `tr()`：`title={tr(title)}`、`accessibilityLabel={tr(props.label)}`、菜单项 `label: tr(item.label)`。
- 中文是源语言：代码里直接写中文；把同一源文案写入全部非源语言词典（`en.ts`、`zh-TW.ts`、`ja.ts`、`ko.ts`、`fr.ts`、`de.ts`、`es.ts`、`pt.ts`、`ru.ts`）。格式：
  - 精确匹配：`"登录中": "Logging in",`
  - 带占位符：源 `"{0}：交易功能本轮暂缓，保持失败关闭。"` → 英文 `"{0}: Trading features are deferred for now and remain disabled (fail closed)."`（`tr()` 按 `{0}` 生成正则，按字面权重排序匹配）。其它语言同样保留 `{0}`。
  - 市场/品种/单位目录词条放对应的 `*-market.ts`（这些文件顶部通过 `localSetting(...)` 引用本地值，注意导入顺序与缓存）。
  - 完整清单见 [I18N.md](I18N.md)。缺键时 `src/i18n/catalog.test.ts` 失败。
- `tr()` 内置对装饰符（排序箭头、勾选框、冒号）、复合句分隔符（`。；，：\n` 等）、空格分词、数量单位（`12手`、`1.5万` 等）与括号结构的递归处理；合约名称（如 `螺纹钢`、`螺纹钢2705`）保持源文案，不翻译。新增词典条目尽量写完整短语，避免和已有条目冲突。
- 不要把可翻译文案拼成无法匹配的长字符串；需要拼接时优先用 `{0}` 模板或让 `Text` 的子元素分别翻译。
- `accessibilityLabel` 也是测试选择器（如 `label:行情列表`、`label:自选代码`）与无障碍名称。改动前先 `grep` 测试里的用法；给新的关键容器/输入框补上 `accessibilityLabel` 便于测试与无障碍访问。

### 1.5 样式

- 用 `class` 字符串（工具类）。共享控件使用主题 token：`bg-background`、`text-foreground`、`text-muted-foreground`、`text-up`、`text-down`、`text-warn`、`bg-primary`、`text-primary-foreground`、`bg-secondary`、`bg-accent`、`bg-card`、`border-border`、`border-input`、`ring-ring`、`rounded-(--radius)`；间距、字号、尺寸用任意值或工具类（`h-6`、`px-2`、`text-xs`、`text-[13px]`）。
- 经典弹窗套件（`src/ui/dialog-kit.tsx`、`src/ui/top-menu.tsx`）、启动页、部分图表沿用参考客户端的固定浅色/深色值（`#f0f0f0`、`#0078d4`、`#23262a`、`#d8d800` 等）。在哪个区域改就保持哪个区域的配色与圆角，不要顺手统一。
- 颜色语义遵循 `DESIGN.md`：红涨绿跌（`up` 红 / `down` 绿）；行情未连接或缺失时价格不着色（`quote-display.ts` 的 `tone: "missing"` / `"neutral"`）。
- 需要图标时从 `src/assets/` 导入（工具栏图标有 `@1.5x` 版本，按现有 `toolbar-icon.tsx` 的方式使用）。

### 1.6 纯逻辑与几何

- 能在无 UI 环境下测的规则都拆成纯 `.ts` 模块并写 `.test.ts`：
  - `quote-display.ts`（`quoteText`、`quoteNumbers` 等返回 `QuoteCell { text, tone, limit? }`；缺失显示 `—` 且 `tone: "missing"`；零价不抹掉真实零量或平盘）。
  - `alert-engine.ts`（规则判定与记录，不读行情）。
  - `chart-geom.ts`、`drawing-shapes.ts`、`timeshare-geom.ts`、`kline-swing.ts`、`tick-trades.ts`、`news-format.ts`、`quote-board.ts`、`quote-columns.ts` 等。
- **画线/图表数据只存数据坐标** `(timeUnix, price)`，从不存屏幕像素；像素换算只发生在 `chart-geom.ts` / `drawing-shapes.ts` / `kline-paint.ts`。拖拽按整根 K 线并夹在已加载区间内；价格按合约最小变动价位 `minPrice` 吸附。
- 金额/价格展示保留合约精度，缺失保持缺失；不要用 `Number(x) || 0` 之类把缺失变成 0。

### 1.7 禁止项（TSX）

- `export default`、class 组件、`any` 断言、`@ts-ignore`、`console.log`、`TODO/FIXME`、硬编码的假行情/假成交、直接把中文交给 `nsh` 原生 `Text`（会跳过翻译）、在 `App.tsx` 之外新增全局快捷键（统一放 `App.tsx` 的 `keymap.bind` 并包 `unlocked()`）、把交易入口从 `TRADE_ENTRIES` 后面放出来。

## 2. Rust 规范（`ext/quantfalcon-native/`）

### 2.1 模块与可见性

- 每个文件顶部用 `//!` 写模块职责与边界（例如 “Live quote fields, settlement and average price stay refused.”、“Screen pixels are never stored.”）。
- 新模块要在父模块的 `mod` 列表声明（顶层在 `lib.rs`）；只为后续阶段准备的独立模块按现状加 `#[allow(dead_code)]` 并保留其测试。
- 默认私有；跨模块用 `pub(crate)`；只有 `lib.rs` 的 `Core`/DTO 与 `live_probe` 需要真正 `pub`。`mod` 顺序与 import 分组跟随文件现状（`std` → 第三方 → `crate::`）。
- 不在业务模块里直接拼 DTO；DTO 与 `Core` 方法集中在 `lib.rs`，业务逻辑放领域模块并被 `Core` 调用。

### 2.2 `Core` 门面与 DTO

```rust
/// 一行说明这个方法做什么、数据从哪来、缺失时是什么状态。
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ExampleDto {
    /// 合约代码。
    pub symbol: String,
    /// 最新价；未连接时为空字符串。
    pub last: String,
}

#[module]
impl Core {
    /// Local F10 rows. Series that are not on disk stay `—`.
    pub fn example_rows(symbol: String) -> Result<Vec<ExampleDto>, error::CoreError> {
        example_module::rows(&symbol).map(|rows| rows.into_iter().map(/* … */).collect())
    }

    /// 需要磁盘/SQLite/网络时用 async + blocking；TSX 侧得到 Promise。
    pub async fn load_example() -> Result<String, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            example_module::load()
        })
        .await
        .map_err(|_| error::CoreError::storage("example load task failed"))?
    }
}
```

- 对 TSX 暴露的每个 `pub` 方法、DTO 结构体和字段都写 `///`（会出现在 `.nsh/types/quantfalcon-native.d.ts`；缺注释 `nsh check` 会警告）。字段注释写清来源与空值含义（如 “`0x47` `+0x58`, chart panel `外盘`.”、“Empty until the live session receives it.”）。
- 含浮点字段的 DTO 去掉 `Eq`（`#[derive(Debug, Clone, PartialEq, JsObject)]`，见 `HistoryBarDto`、`IndicatorPointDto`）。
- 数值对外统一 `String`：缺失或未解码用空字符串 `""`（不是 `"0"`、不是 `"--"`——破折号是前端的事）；内部保留 `Option<f64>`、`Option<String>` 等真实类型，只在 `Core` 边界格式化。整数枚举/计数（如 `u32` 数量）可以直接暴露。
- 方法命名沿用现有前缀，便于在 `CoreModule` 里定位：`quantfalcon_market_*`（行情会话）、`market_query_*` / `market_request_*`（查询与实时请求）、`news_*` / `info_chain*` / `calendar_*`、`formula_*`、`local_*`、`screen_*`、`add_*/remove_*`。
- 不要改已有方法的 Rust 名或参数顺序来“美化”生成后的 TS 名——会破坏调用方与测试。需要新名字就加新方法。

### 2.3 错误处理与失败关闭

- 统一 `crate::error::CoreError`：`CoreError::invalid(module, message)`（输入/解析不合法）、`not_connected(module, message)`（数据源不可用）、`not_implemented(module, operation)`、`storage(message)`、`LiveTradingDisabled`。
- `module` 用简短小写标识（`"warn"`、`"indicator"`、`"holiday"`、`"formula"`、`"layout"`、`"storage"`、`"trading"` 等）；`message` 跟随模块现有语言（很多是中文用户文案）。
- 生产路径避免 `unwrap()` / `expect()`；用 `let Some(x) = … else { return … }`、`ok()`、`unwrap_or_default()` 处理。锁失败用 `.unwrap_or_else(|e| e.into_inner())`（容忍毒锁，文件内通常封装成 `fn lock()`）。测试代码可以 `unwrap()`。
- 解析失败要么返回错误，要么跳过并保持空/UNKNOWN；不得用猜测的默认值填充看起来真实的行情、成交、K 线或财务数字。
- 错误字符串包含上下文（解析哪个文件、哪一段），但**绝不含口令、令牌或账号敏感值**。

### 2.4 全局状态、并发与后台线程

```rust
static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));

fn lock() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}
```

- 常量初始化用 `static X: Mutex<T> = Mutex::new(…)`（`const fn`）或 `LazyLock<Mutex<…>>`；计数/开关用 `AtomicBool`/`AtomicU32`；模块间传递用 `std::sync::mpsc` 通道。
- 后台线程用 `std::thread::Builder::new().name("startup-quotes".into()).spawn(…)` 并处理/记录 panic（参考 `startup.rs` 的 `spawn`）。
- 代码里没有 tokio/async-std 依赖。`Core` 的 `pub async fn` 只是门面：用 `blocking(move || { storage::bind_runtime_dir(dir); … })` 把阻塞工作交给 NSH 的阻塞线程池，再 `.await` 并映射 `JoinError`。
- `storage.rs` 的全局 `STORE`/`BOUND_DIR`/`TEST_DIR` 模式：数据库打开失败时退回内存存储；测试通过 `bind_runtime_dir` 与 `test_guard()` 隔离。

### 2.5 平台、FFI 与敏感数据

- 只有 Windows 需要的功能包在 `#[cfg(windows)]` 中，并为其他平台提供 `#[cfg(not(windows))]` 回退（返回空字符串、`false`、错误或直接用标准库实现），保证 macOS/Linux 的 `cargo check`、`cargo test`、`nsh check` 通过。
- `unsafe` 仅用于 `windows-sys` 调用与敏感内存零化；每个 `unsafe` 块要让安全理由显而易见（已有注释如 “The bytes are part of the program, so they outlive the asynchronous playback.”、“Volatile writes keep the clearing operation from being optimized away.”）。
- 凭据：只经 Windows 凭据管理器（`CredWriteW`/`CredReadW`/`CredDeleteW`，`market/quantfalcon/credentials.rs`）或本地 QuantFalcon 已保存文件，读取后放在 `SavedLogin`（`Drop` 时 `write_volatile` 清零）；任何 DTO 都不含口令；日志不打印口令。凭据管理器测试使用隔离的测试 target 名。
- 测试里不得写入真实账号/口令，也不得访问真实服务器。

### 2.6 私有组件的条件编译

- 依赖私有登录实现的文件通过 `#[cfg(quantfalcon_private_login)] include!("../../private/…")` 与 `#[cfg(not(quantfalcon_private_login))] include!("public/…")` 二选一。新代码若触及登录请求/签名/凭据读取，**保持两套分支都能编译**：公开分支返回 `RequestUnavailable::LocalImplementationMissing` 等失败关闭结果。
- 不要把公开分支改成“能登录”的近似实现，不要在仓库里创建 `private/` 目录；`build.rs` 已对“私有文件不完整”直接 panic。

### 2.7 Rust 测试

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_price_stays_empty() { /* … */ }
}
```

- 小模块测试内联在同文件底部；大模块（`market/domain`、`market/query`、`market/query/historical_provider`、`market/quantfalcon`、`transport`）用独立 `tests.rs` / `*_tests.rs`。
- 测试名是行为句子（`filters_quotes_and_keeps_missing_values_missing`、`execute_without_bars_stays_closed`、`rejects_unknown_or_missing_panels`）。
- 触碰 SQLite 全局状态的测试先 `let _guard = storage::test_guard();`。
- 依赖本机 QuantFalcon 安装目录或私有夹具的断言用 `if path.is_file() { … }` 或 `#[cfg(quantfalcon_local_data)]` 守卫，使公开环境仍能通过（或按设计在缺少夹具时跳过）。
- socket 测试只用 `127.0.0.1` 回环与内联 `TestData`，注释注明；不要新增长时间等待或依赖外网。

### 2.8 构建脚本与依赖

- 新增 `local_values` 常量：在 `build.rs` 的 `defaults` 表添加 `(KEY, "默认值", 是否暴露给前端)`；需要前端读取的键同时加入 `src/local-settings.ts` 的 `LocalSetting` 联合类型。注意 `private/local_values.txt` 存在时每个默认键都必须出现。
- 不改 `build.rs` 的三个 cfg 判定逻辑；不删除 `quantfalcon_local_data` 相关夹具引用。
- 新增 crate 依赖前先确认没有现成能力（`std`、`nsh_core` 已提供 `blocking`/`data_dir` 等）；确需新增时同步 `Cargo.toml`、让 cargo 更新 `Cargo.lock`，并在说明里提及第三方声明影响。

## 3. 测试规范

### 3.1 前端纯逻辑测试（`src/**/*.test.ts`）

```ts
import { expect, test } from "nsh/test";
import { quoteText } from "./quote-display";

test("blank remains missing without turning into zero", () => {
  expect(quoteText("")).toEqual({ text: "—", tone: "missing" });
});
```

- 不 `open` 应用，直接导入被测模块；毫秒级运行。新增纯逻辑模块（几何、解析、显示规则、格式化、规则引擎）应同时新增本类测试。
- 断言写边界：空值、0 与缺失的区别、四舍五入/精度、跨日/跨零点、负数/非法输入、`undefined`。

### 3.2 前端端到端测试（根目录 `App.*.test.tsx`）

```ts
import { expect, open, test } from "nsh/test";

function openDesktop() {
  return open("./App.tsx", { width: 1280, height: 1200, platform: "windows" });
}

test("workspace tabs switch without inventing kline data", async () => {
  const app = await openDesktop();
  await app.waitFor("主力合约");
  await app.press("自选");
  await app.press("日线");
  await app.waitFor("K线工作台");
  expect(app.texts().some((text) => text.trim() === "未选择合约")).toBe(true);
});
```

- 统一 `platform: "windows"`（布局/快捷键按目标平台）；测试进程自动跳过启动画面（见 ARCHITECTURE §3）。
- 用 `app.waitFor(...)` 等状态出现，不用固定 `sleep`；操作按钮/标签用 `app.press("标签")`、`app.press("label:名称")`、`app.press("名称 >> nth=0")`；输入用 `app.type("label:自选代码", "rb2701")`；滚动 `app.scroll("label:行情列表", 2800)`；断言用 `app.texts()` 与 `app.layout(...)`。
- 测试强调“不造假”：很多用例断言空价格显示 `----`/`—`、未选择合约、无交易入口、`NoData`、状态文本为“行情未连接/已连接/已发送登录请求”之一等。修改相关 UI 文本时同步更新测试与英文词典。
- 新测试文件放在根目录命名 `App.<主题>.test.tsx`；单个大功能里补用例时加在对应现有文件。
- 测试不要依赖外部网络或本机 QuantFalcon 安装；登录相关只断言失败关闭/状态可见。

### 3.3 何时跑哪些测试

| 改动范围 | 至少运行 |
|---|---|
| 任意 | `nsh check` |
| 某个纯逻辑 `.ts` | 对应 `nsh test src/....test.ts` |
| `src/store.ts` / 行情显示 / 自选 | `nsh test App.test.tsx`、`App.columns.test.tsx`、`App.r1c.test.tsx`、`src/pages/quote-display.test.ts`、`src/pages/quote-board.test.ts` |
| `App.tsx` / `src/menus/*` / 停靠布局 | `nsh test App.menus.test.tsx`、`App.parity.test.tsx`、`App.test.tsx`、`App.restore-check.test.tsx` |
| K 线 / 指标 / 画线 / 公式 | `nsh test App.kline-chart.test.tsx`、`App.kline-draw.test.tsx`、`App.kline-parity.test.tsx`、`src/chart-geom.test.ts`、`src/drawing-shapes.test.ts`、`src/pages/kline-paint.test.ts` |
| i18n | `nsh test src/i18n/catalog.test.ts`、`App.language.test.tsx`、`App.brand.test.tsx` |
| Rust 模块 | `cargo test --manifest-path ext/quantfalcon-native/Cargo.toml <模块路径或测试名>`，再跑相关 TSX 测试 |
| 大范围改动 / 结束前 | `nsh test`（全部）与 `cargo test` |

`cargo test` 基线：393 passed / 3 failed / 6 ignored（3 个既有失败见 AGENTS.md §2）。不要为了让测试全绿去改这三个失败测试或删掉夹具依赖断言，除非任务明确要求处理它们。

## 4. 常见任务手册

### 配方 A：新增或修改一个原生接口

1. 在对应领域模块实现逻辑（如 `ext/quantfalcon-native/src/whatever.rs`），写 `#[cfg(test)]` 单测。
2. 在 `lib.rs` 定义 DTO（`#[derive(Debug, Clone, PartialEq, Eq, JsObject)]`，每个字段 `///`，数值用 `String`，缺失 `""`）。
3. 在 `impl Core` 中添加方法并写 `///`：纯内存用 `pub fn`，涉及磁盘/SQLite/网络用 `pub async fn` + `blocking` 模板；错误用 `CoreError`。
4. 运行 `nsh build`（或 `nsh test` / `nsh run`）让 nsh 重新从 Rust 源码生成 `.nsh/types/quantfalcon-native.d.ts`（导出内容变化时更新，未变则不改写）；不要手改该文件。之后 `nsh check` 校验 TS 侧调用类型。
5. 在 `src/store.ts` 或页面中按 camelCase 调用（`Core.exampleRows(...)`）；同步失败调用包 `try/catch`。
6. 验证：`cargo test` 对应测试；相关 `nsh test`。

### 配方 B：新增一个持久化界面设置

1. `src/menus/state.ts`：定义类型与默认值；用 `saved<T>("key_name", initial, accept)` 创建；把该对象加入 `ALL` 数组（否则不会加载）。
2. `key_name` 只用 `[A-Za-z0-9_]`（Rust `settings.rs` 校验，存储为 `ui_state.set:key_name`，值为 `JSON.stringify`）。
3. 如果值是新的结构，在 `accept` 中做字段收窄/合并默认值（参考 `options`、`indicatorParams`、`quoteColumnLayouts`）。
4. 若是主窗口布局/副图高度/分时天数这类已有专门接口的，不要走 `saved()`，沿用 `Core.loadDockLayout/saveDockLayout`、`loadSubPaneHeights/saveSubPaneHeights`、`loadTimeshareDays/saveTimeshareDays`。
5. 验证：`nsh check` + 使用该设置的页面测试。

### 配方 C：新增/修改界面文案

1. 代码里写中文源文案，用 `Text`（来自 `src/ui/localized`）渲染；非 Text 属性显式 `tr(...)`。
2. 在全部非源语言词典加入同一键的译文（键与源文案逐字一致，包括标点与占位符 `{0}`）；市场/单位/品种词条放对应 `*-market.ts`。不要只补英文。
3. 若原中文被测试引用（`app.waitFor("…")`、`app.press("…")`、`expect(app.texts())`），先搜 `grep -n "原文" App.*.test.tsx` 并决定是否同步更新测试。
4. 验证 `nsh test src/i18n/catalog.test.ts`、`nsh test App.language.test.tsx` 及相关 App 测试。

### 配方 D：新增一个对话框或独立窗口

1. 小型对话框/经典 Windows 风格表单：用 `src/ui/dialog-kit.tsx` 的 `Dialog`、`Btn`、`Label`、`Check`、`Field`、`Choice`、`ListTable`，文件放 `src/menus/*-dialogs.tsx`。
2. 需要由菜单打开且全局唯一的对话框：在 `src/menus/state.ts` 的 `DialogName` 联合类型中加入名字（窗口 id 自动为 `quantfalcon-<name>`），在 `src/menus/menus.tsx` 对应菜单项里 `onSelect: () => openDialog("name")`，并在 `App.tsx` 根 `View` 渲染带 `dialogOpen("name")` 判断的组件（参考 `AlertDialogs`、`PersonalDialogs`、`SystemDialogs`）。
3. 非对话框的独立窗口：`Window.open(() => <Window id="…" title={tr(…)} defaultSize={…}>…</Window>, { id, … })`，渲染前检查 `Window.get(id)` 避免重复（参考 `App.tsx` 的 `openDetachedWindow`、`openKlineCopyWindow`）。
4. 对话框里的 `accessibilityLabel` / 标题用中文并通过 `tr()` 翻译；为新对话框补齐全部界面语言词典。
5. 验证：在根目录新增/扩展 `App.*.test.tsx`，用 `app.press` 打开、`app.waitFor` 断言内容。

### 配方 E：新增纯逻辑模块 + 单测

1. 在 `src/`（跨页面）或 `src/pages/`（页面专用）创建 `kebab-name.ts`，只导入类型与纯函数，不导入 `Core`、不触碰 `signal`。
2. 导出纯函数与类型，避免全局可变状态；输入非法返回值/`undefined` 而不是抛错（或按同目录既有约定）。
3. 创建 `kebab-name.test.ts`：用 `nsh/test` 的 `test`/`expect`，覆盖空值/边界/往返性质（如几何映射 round-trip）。
4. 验证：`nsh test src/....test.ts`。

### 配方 F：新增 SQLite 表或读写

1. 在 `storage.rs` 的 `open_db` 中 `CREATE TABLE IF NOT EXISTS …`；需要兼容旧库时写幂等迁移（参考 `migrate_drawings`）。
2. 提供 `pub fn …` 访问函数，统一返回 `Result<_, CoreError>`；`ensure_open` 后若 `store.conn` 为 `None`，按现有模式退回内存存储或返回空。
3. 在 `Core` 加 `pub async fn` 包装并走 `blocking` + `bind_runtime_dir` 模板。
4. 若允许 `clean_cache` 清理，白名单 `CACHE_TABLES` 目前只有 `bars`、`ticks`——不要随意扩大。
5. 单测：用 `storage::test_guard()` 与临时目录；不要依赖真实用户目录。

### 配方 G：修改行情/历史数据解析

1. 先定位模块：实时 8206 帧解析在 `quote/live.rs`、`quote/packet47.rs`、`quote/consumption.rs`、`quote/reassembly.rs`、`quote/packet05.rs`、`quote/kaiping.rs`；K 线响应在 `market/kline_network.rs`；分时在 `market/minute*.rs`；本地 `.dat` 在 `historical_data.rs`、`kline.rs`；统一查询在 `market/query.rs` 与 `historical_provider.rs`。
2. 保持失败关闭：字段缺失/未解码/长度不符 → 返回空或错误，不要猜测默认值；新增命名行情字段要更新 `QuoteRowDto`/`ContractLookupDto` 的 `///` 文档并注明帧偏移来源（如 “`0x47` `+0x58`”）。
3. 用内联构造的字节/帧写单测（参考 `market/kline_network.rs` 的 `tests` 模块、`quote/packet47.rs` 测试）；如果改动了已有测试断言的行为，确认是需求变化而非掩盖问题。
4. 验证：`cargo test` 相关模块 + `nsh test App.r1c.test.tsx`、`App.test.tsx`。

### 配方 H：新增 App 端到端测试

1. 在根目录新建 `App.<主题>.test.tsx` 或在现有文件追加 `test("行为描述", async () => { … })`。
2. `open("./App.tsx", { width: 1280, height: 900, platform: "windows" })`；若测试需要启动画面，参考 `App.startup.test.tsx`：在 `open` 选项里传 `clock: {}` 与 `modules: { "quantfalcon-native": { "Core.startupScreenEnabled": true } }` 等替身（`nsh/test` 支持按导出名替换原生模块，用法见 `.nsh/types/nsh/test.d.ts` 的 `OpenOptions.modules`）。
3. 用 `waitFor` 等待关键文本；通过 `press` / `type` / `scroll` 走用户路径；最后用 `app.texts()`、`expect(...).toContain(...)`、`toHaveLength`、`toBe` 等断言可见文本与已渲染状态，尽量断言“空值仍是空值 / 未接入明确提示”这类不变量。
4. 需要时查看 `App.parity.test.tsx`、`App.r1c.test.tsx` 的现有断言风格以保持一致。
5. 验证：`nsh test App.<主题>.test.tsx`。

## 5. 提交前检查清单

- [ ] `nsh check`：无新增错误；新增的 Rust 导出项都有 `///` 文档（不增加 nsh 警告）。
- [ ] `cargo test --manifest-path ext/quantfalcon-native/Cargo.toml`：无新增失败（仅允许既有的 3 个失败）。
- [ ] 改动的 TSX/TS 对应 `nsh test` 通过；涉及公共外壳/菜单/i18n 时跑了相应 `App.*.test.tsx`。
- [ ] 没有伪造任何数据；没有打开真实交易或 `TRADE_ENTRIES`；没有引入凭据、私有文件或真实服务器地址。
- [ ] 没改 `.nsh/` 生成物、`Cargo.lock`（除非 cargo 更新）、`LICENSE`、`CONTRIBUTING.md`、`SECURITY.md`、`THIRD_PARTY_NOTICES.md`。
- [ ] 新中文文案已写入全部界面语言词典；新测试/文档与改动一致。
- [ ] 只改了必要的文件；最终说明里如实写明已验证与未验证的内容（例如无法在 Windows 宿主上目视检查时说明仅做了 headless 测试）。

## 6. 常见陷阱

1. **`nsh check` 只按现有声明做类型检查**：改完 Rust 导出签名后，`.nsh/types/quantfalcon-native.d.ts` 可能还是旧的；运行 `nsh build` / `nsh test` / `nsh run` 时 nsh 才会重新从 Rust 描述导出并更新声明（内容有变化才改写文件），之后再跑 `nsh check`。类型仍报旧签名时先想到这一点（`nsh check` 通常几十秒，其中大部分是 `cargo check`；`nsh build` / `nsh test` 切换构建产物后的首次 `nsh check` 可能需数分钟，实测最长约 3.5 分钟）。
2. **`nsh test` 首次很慢**：它会在 `.nsh/rust/` 下构建 Rust crate（实测 2m30s）与 headless runner（实测 6m52s，含 nsh 运行时与字体/图形依赖）；完成之后单个纯逻辑测试文件不到 1 秒。`cargo test` 不会自动执行——`nsh.json` 没有 `"rust"` 字段。
3. **`/docs/` 被 gitignore**：不要在 `/docs/` 放需要版本管理的文档（包括本 AI 文档集，它位于 `ai-docs/`）。`/testdata/`、`/reference/`、`/private/`、`_audit_out/` 等同理。`scripts/linux-sysroot.py` 当前也处于未跟踪状态，提交时别顺手 `git add -A`。
4. **测试进程识别**：`bridge::test_process()` 通过可执行文件名（`headless`、`nsh-test`、`-test`、`test.exe`）判断，决定跳过启动画面并禁用自动登录（`autostart_allowed`）。所以 `App.*.test.tsx` 里 `open("./App.tsx")` 直接进主工作区；而手动 `nsh run` 会先看到启动画面（设置 `QUANTFALCON_LIVE_AUTOSTART=0` 可禁用自动登录，启动页显示全部“未启用”并在最短展示时间后自动进入主界面）。
5. **测试平台固定为 Windows 语义**：`open(..., { platform: "windows" })`；真实运行时默认宿主是本机 OS。改快捷键、窗口、菜单时要考虑两者。
6. **`TRADE_ENTRIES = false` 的影响面**：它隐藏账户菜单、交易面板入口与 `ctrl+3`；`App.restore-check.test.tsx` 断言没有交易入口。不要为了调试把它改成 `true` 后忘记改回。
7. **两套视觉并存**：新建共享控件用 `theme.json` token；改经典弹窗请保持浅色固定色。`theme.json` 的圆角是 `0px`，而 `DESIGN.md` 写的是 6pt/8pt——需要改圆角时先向用户确认，不要单方面“修正”。
8. **`#[allow(dead_code)]` 与独立模块**：`transport/`、`quote/transport.rs`、`market/minute_*`、`market/domain` 等是分阶段实现、带测试的独立模块，当前未必被 UI 主路径调用；不要因为编译器提示未使用就删除或接入。
9. **`Core.localSettings()` 只返回 `build.rs` 里 `frontend = true` 的键**：新增本地化常量后要同时更新 `build.rs` 的 `defaults` 表、`src/local-settings.ts` 的联合类型，以及（若为品牌相关）`BRAND_RULES`/`BRAND_TEST_DATA` 的约定。
10. **错误消息是展示文本**：`String(error)` 直接进 UI/日志；不要吞掉或改写为英文技术栈，也不要让它包含凭据。
11. **空值语义**：Rust DTO 缺失 = `""`；前端显示 `—`（`quoteBlank`）或 `----`（期权等表格）。`Option::None` 不能变成 `0`；真实 `0`（如平盘涨跌、零持仓）也不能被当作缺失隐藏。
12. **`nsh check` 有既有警告**：cargo 的 95 条 unused/dead_code 警告与 1 条 nsh 文档注释警告是当前基线，不要为了“清零警告”大改无关代码；但新增导出不要引入新的 nsh 警告。
13. **手动探针示例**：`ext/quantfalcon-native/examples/*` 会读取本机安装配置并连接真实行情/资讯服务器做只读诊断，不要把它们接入测试或自动运行。
