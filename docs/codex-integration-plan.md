# Rfuzz 单二进制 CLI + TUI 融合实施方案（直接交给 Codex 执行）

> **给 Codex 的最高优先级说明（请先读完再写代码）**
> 1. **目标**：`rfuzz` **单个可执行文件**同时具备完整 **CLI** 和完整 **多任务 TUI** 能力，**共享同一套 `src/cli.rs`、`src/config.rs`、`src/engine/`**（进程内直接调用引擎，**严禁** `std::process::Command` 子进程套壳，也**严禁**继续把 TUI 限制成“只读本地摘要的离线查看器”）。
> 2. **不要推倒重来**：当前分支 `src/tui/ui/` 里的主题（`theme.rs`）、布局（`layout.rs`）、侧栏与顶底栏（`chrome.rs`）、弹窗（`dialogs.rs`）、文件选择器（`picker.rs`）、命令面板/帮助/双语体系（`action.rs`、`i18n.rs`）已经做得很好，**直接复用**。
> 3. **真正要改的是内核**：把 `src/tui/` 里“只读 7 个汇总数字 + 假动画播放（`state/playback.rs`）”替换成**真实的 `engine::run_with` 多任务运行、实时命中流、请求/响应查看、筛选聚类、CLI 全参数表单**。
> 4. **移除独立离线包**：删除 `viewer/` 目录（不再拆分无网络栈的 `rfuzz-viewer`），统一只构建根目录的单个 `rfuzz` 二进制。
> 5. **CLI 零回归**：所有现有 CLI 参数、默认值、stdout/stderr 输出、`-dry-run` 输出、退出码、文件输出格式必须 100% 保持不变。
> 6. **安全边界**：任何真实 HTTP 请求（启动任务、单条重放）都必须经过用户的明确确认弹窗；预演、编辑、导入、演示模式严禁发包；自动化测试只连本地 `tokio::net::TcpListener` 假服务，严禁访问外网。

---

## 1. 单二进制入口与模式路由（`src/main.rs` + `src/tui/mod.rs`）

同一个 `rfuzz` 二进制按参数自动路由：

| 调用方式 | 模式 | 行为 |
| --- | --- | --- |
| `rfuzz -u ... -w ...`（任何非 `tui` 参数） | **CLI** | 走原 `run_cli()`，行为 100% 不变 |
| `rfuzz`（无参数，且 stdin/stdout 均为终端） | **TUI** | 打开多任务工作台，创建一个空白草稿任务 |
| `rfuzz`（无参数，非交互式终端/管道） | **CLI** | 打印 CLI 帮助并按原逻辑退出 |
| `rfuzz tui` / `rfuzz --tui` | **TUI** | 打开多任务工作台 |
| `rfuzz tui <任意 CLI 参数>` | **TUI** | 解析 CLI 参数预填为一个草稿任务，停在配置页（**不自动发包**） |
| `rfuzz tui --autostart <CLI 参数>` | **TUI** | 预填草稿后直接弹出启动确认框（仍需用户确认才发包） |
| `rfuzz tui --open a.jsonl [b.jsonl ...]` | **TUI** | 以只读方式打开 CLI 产出的 JSONL 命中记录（兼容旧摘要 JSON） |
| `rfuzz tui --session work.rfuzz-session` | **TUI** | 恢复一组任务配置为草稿（不自动发包） |
| `rfuzz tui --demo` | **TUI** | 载入 3 个本地模拟任务（不发包，用与真实引擎相同的事件接口投递） |

TUI 专属参数：`--lang zh|en`、`--theme auto|dark|light`、`--ascii`、`--max-running N`（默认 3）、`--autostart`、`--open`、`--session`、`--demo`。
解析 `rfuzz tui <CLI 参数>` 时，将 `cli::normalize_ffuf_style_args` 设为 `pub(crate)` 并复用，确保 `-mc`、`-fc`、`-rate` 等单横线长参数在 TUI 入口下同样生效。

---

## 2. 现有代码保留 vs 替换清单

| 现有文件 | 处理方式 | 说明 |
| --- | --- | --- |
| `viewer/` | **删除** | 统一为根目录单个 `rfuzz` 二进制 |
| `src/tui/ui/theme.rs`, `layout.rs`, `text.rs` | **保留复用** | 配色、16色/`NO_COLOR`/ASCII、响应式断点已达标 |
| `src/tui/ui/chrome.rs`, `dialogs.rs`, `picker.rs` | **保留并扩展** | 复用顶底栏、侧栏、弹窗变暗、文件选择器（用于选字典/原始请求/输出路径） |
| `src/tui/action.rs`, `keymap.rs`, `i18n.rs` | **保留并扩展** | 保持唯一动作注册表与中英文配对测试，补充运行/筛选/表单动作 |
| `src/tui/state/playback.rs`, `ui/playback.rs` | **重构替换** | 删掉数学曲线假动画，改为真实 `RunStore` + `--demo` 事件模拟器 |
| `src/tui/ui/setup.rs` | **重构替换** | 从“打开本地 JSON 菜单”升级为 **CLI 全参数分组表单 + 右侧实时预演面板 + 底部等价 CLI 命令行** |
| `src/tui/ui/views.rs` | **重构替换** | 结果页从“7 个汇总指标”升级为 **实时命中表 + 右侧请求/响应/信息详情 + 响应聚类面板**；错误页显示分类 + 失败样本；日志页显示引擎/预检查/ulimit/结束摘要日志 |
| `src/tui/ui/overview.rs`, `state/overview.rs` | **保留并接入真实数据** | 显示所有真实任务（草稿/排队/预检查/运行中/暂停/停止/完成/失败）及真实速率/ETA/FD 占用 |
| `src/tui/state/compare.rs`, `ui/compare.rs` | **增强** | 除统计数字差值外，增加**命中条目差异**（仅 A 有 / 仅 B 有 / 同 URL 响应签名变化） |
| `src/tui/state/export.rs`, `session.rs` | **升级** | 导出复用 `src/output/jsonl.rs` 和 `src/output/csv.rs` 保证与 CLI 格式一致，另支持 URL 列表与 Markdown 报告；会话文件保存每条任务的 `名称<TAB>CLI命令` |

---

## 3. 核心架构：进程内引擎接入（不套壳、不改 CLI）

### 3.1 引擎 API（新增 `src/engine/run_api.rs`）

在 `src/engine/` 暴露可嵌入接口，原 `pub async fn run(config: Config) -> Result<()>` 保持行为完全不变：

```rust
pub async fn run_with(config: Config, hooks: RunHooks) -> Result<RunSummary>;

pub struct RunHooks {
    pub sink: Arc<dyn EventSink>,            // 每个任务各自绑定 TaskId
    pub control: RunControl,                 // 暂停 / 继续 / 停止 / 动态并发 / 动态速率
    pub quiet: bool,                         // true 时严禁写 stdout/stderr，不创建 indicatif 进度条
    pub progress: ProgressReporter,          // 共享句柄，TUI 渲染帧直接读取 snapshot()
    pub global_limiter: Option<RateLimiter>, // 多任务共享的全局限速器
}
```

**必须完成的 5 项引擎改造：**

1. **事件流（`EngineEvent`）**：
   - `Phase(RunPhase)`：`LoadingWordlists` / `Prechecking` / `Running` / `Stopping` / `Finished` / `Failed(String)`
   - `Plan(Box<Plan>)`：启动时的执行计划
   - `Log { level, message }`：替代 `eprintln!` 和引擎内 `tracing::warn!`
   - `Precheck { round, rounds, done, total, reachable }`：预检查实时进度
   - `Hit(Box<HitEvent>)`：包含 `seq`、`OutputRecord`、`raw_request: Option<String>`、`raw_response: Option<String>`（按 `body_preview_bytes` 截断）、`raw_saved_path: Option<String>`、`replayed: bool`、`at: Duration`
   - `Error(Box<ErrorEvent>)`：包含 `kind: ErrorKind`、`url`、`input: InputMap`、`message`、`at`
   - `Finished(Box<RunSummary>)`：与原 `emit_summary` 相同字段 + `stopped_by_user: bool`
2. **运行控制（`RunControl`）**：
   - `paused`（`watch::Sender<bool>`）、`stop`（`AtomicBool` + `Notify`）、`concurrency`（`AtomicUsize`）、`rate_per_sec`（`AtomicU64`）。
   - `scheduler.rs` 的三条调度路径（`run_with_case_queue`/`run_with_order_batches`、`run_with_scoped_stop`、`run_with_global_scoped_stop`）以及 `precheck::run` 在派发新请求前检查停止、等待暂停解除，并读取动态 `concurrency`。
   - `RateLimiter` 改为内部持有 `Arc<AtomicU64>`（纳秒间隔，0 = 不限），提供 `set_rate(Option<u64>)`；`worker::execute_case` 先等任务限速器，再等可选 `global_limiter`。
   - CLI 路径使用 `RunControl::inert()`，零额外开销。
3. **静默输出（`quiet = true`）**：
   - 不创建任何 `indicatif` 进度条。
   - 若设置了 `-o`，只写文件，**不包** `MirroredResultWriter`（避免写 stderr）；未设置 `-o` 时不写 stdout。
   - 所有 `eprintln!` 与引擎内 `tracing::warn!` 走 `Reporter` 抽象：CLI 照旧输出，`quiet` 模式转成 `EngineEvent::Log`。
   - `-od` 原文保存、`-replay-proxy` 自动重放、`-error-log`、`-summary-json` 在 TUI 模式下照常执行。
4. **计划与限制提取**：
   - 把 `print_execution_plan` 拆为 `pub fn build_plan(config: &Config) -> Result<Plan>` + 打印；`Plan` 增加目标主机摘要（固定主机或“来自关键字 X，共 N 个”）。加快照测试锁死 CLI `-dry-run` 输出逐字节不变。
   - 把 `runtime_limits::apply_startup_limits` 拆出纯计算函数，供 TUI 汇总所有运行中任务的预计 FD 占用并在顶栏和启动确认框展示。
5. **进度快照增强 & 内存字典**：
   - `ProgressState` 增加：可配置数量的 `top_signatures(n)`（带示例输入和是否被过滤标记）、最近 60 秒每秒完成数环形缓冲（火花线）、2xx/3xx/4xx/5xx 分段计数、按 scope 停止的分组数。
   - 新增内部 `WordlistSource::Inline(Arc<Vec<String>>)`（不暴露给 CLI），解决 TUI 下不能从 stdin 读 `-w -` 的问题（支持直接粘贴字典内容）。

### 3.2 TUI 运行时与多任务调度（`src/tui/runtime.rs` + `src/tui/manager.rs`）

- 后台启动**一个共享的 `tokio::runtime::Runtime` 线程**，承载所有并行任务、防抖预演计算（300 ms）、单条重放请求。
- 事件通道：`std::sync::mpsc::channel::<(TaskId, EngineEvent)>()`，UI 主循环每帧 `drain`（单次上限 20,000 条），绘制节流 15 fps（约 66 ms），空闲不重绘。
- **多任务并发与排队**：`max_running` 默认 3，超出自动进入 `Queued`，按侧栏顺序在有空位时自动启动并给出非打断通知。
- **跨任务冲突检查**：
  - 两个活跃/排队任务共用同一 `-o` / `-od` / `-error-log` / `-summary-json` 路径 → **阻止启动**并指出冲突任务。
  - 访问同一目标主机、FD 合计接近上限、未设置输出文件 → **警告**（在预演面板和启动确认框显示）。
- **内存上限**：全部任务共享 256 MiB 原文缓存上限、单任务 200,000 条命中上限、错误样本每类 200 条、日志每任务 5,000 行；超出原文上限时按最旧优先释放原文（详情页提示可按 `r` 重放获取）。
- **退出保护**：退出时若有运行中任务或未保存命中，弹出确认框；停止后最多等待 3 秒让文件 flush 完成；`Ctrl+C` 1 秒内连按两次强制退出；始终保证终端恢复。

---

## 4. 关键界面与 CLI 全覆盖要求

1. **配置页（`1 配置`）**：
   - 三栏：分组导航（目标 / 字典 / 匹配与过滤 / 性能与调度 / 预检查 / 命中后停止 / 输出 / 网络与 TLS / 响应处理 / 预留参数）+ 表单 + 右侧实时预演面板（调用 `build_plan`）。
   - 底部常驻实时等价 CLI 命令行，`y` 复制（OSC 52），`i` 粘贴 CLI 命令导入（新增轻量依赖 `shell-words`，不认识的参数逐条提示不静默丢弃），`Ctrl+S` 保存为 `.rfuzz`（单行 CLI 命令）。
   - 任务一旦确认运行，该任务配置冻结为只读；按 `c` 复制为新草稿即可修改再跑。
   - **自动化全覆盖测试（必做）**：新增单元测试 `every_cli_argument_is_mapped`，遍历 `<cli::Cli as clap::CommandFactory>::command().get_arguments()`，断言每一个 CLI 参数都在 `form.rs` 映射表中（映射到表单字段、或标注为 `CliOnlyDisplay` / `Reserved`），并对 README 中全部示例命令做 `from_argv → to_argv → Cli::try_parse_from` 往返一致性校验。
2. **启动确认框（`F5` / `Ctrl+R`）**：
   - 展示目标主机、预计请求数、并发/速率、结果保存路径、当前并发任务数/是否排队、跨任务冲突/FD 警告，要求用户确认授权范围后才开始；也可按 `F6` 只做预演写入日志页。
3. **结果页（`2 结果`）**：
   - 顶部进度条 + 统计行（命中/过滤/错误/跳过 + 2xx/3xx/4xx/5xx + 60 秒火花线 + 预检查进度/scope 停止提示）。
   - 左侧实时命中表（`#`、状态着色、大小、词、行、耗时、输入，可选 URL/标题/Location；默认跟随最新，上翻自动暂停跟随；`<`/`>` 排序；`m` 标记；`g` 按 `(状态,大小,词,行)` 分组折叠噪声；`x` 一键隐藏同类；`/` 实时筛选 `s:200,302 !size:0 admin re:/.../`）。
   - 右上详情面板（请求 / 响应 / 信息三子标签，`c` 复制 curl、`C` 复制原始请求、`u` 复制 URL、`r` 确认后重放单条并对比差异、`b` 发往重放代理、`z` 全屏）。
   - 右下响应聚类面板（展示所有响应含被过滤项的 Top 20 签名，`a` 聚焦、`Enter` 筛出、`x` 隐藏、`f` 带入 `-fs` 复制为新草稿）。
   - 完成 ≥ 500 请求且命中率 > 80% 时，表格顶部提示缺少过滤条件。
4. **错误页（`3 错误`）与日志页（`4 日志`）**：
   - 错误页：左 8 类错误统计与占比条，右选中分类最近 200 条失败样本，支持 `e` 导出失败输入为字典，超时/FD 异常时给出针对性建议。
   - 日志页：归档该任务的预演计划、预检查进度、`tracing`/ulimit 警告、运行结束摘要。

---

## 5. 分阶段执行顺序与验收（每阶段必须 `cargo fmt --check` + `cargo clippy --all-targets -- -D warnings` + `cargo test` 全绿）

先整理/提交当前工作区 15 个未提交 UI 打磨改动，并删除 `viewer/`，然后按顺序推进：

- **阶段 1：引擎可嵌入改造（不碰 UI）**
  - 完成 `src/engine/run_api.rs`、三条调度路径 + 预检查控制、`RateLimiter` 动态/全局限速、`Reporter` 静默输出、`build_plan`、`runtime_limits` 纯计算、`ProgressState` 增强、`WordlistSource::Inline`。
  - **验收**：本地 `TcpListener` 集成测试验证命中事件与 JSONL 一致、暂停/继续/停止生效、`quiet = true` 无 stdout/stderr 输出、同一运行时并行跑 3 个 `run_with` 互不串扰且全局限速生效；`-dry-run` 快照逐字节不变。
- **阶段 2：接入后台运行时与真实单任务结果流**
  - 接入 `runtime.rs` + `rfuzz tui <CLI 参数>` / `--autostart` + 启动确认框。
  - 重做结果页（实时命中表 + 请求/响应/信息详情 + 聚类面板）、错误页（真实样本）、日志页（真实日志）及运行控制（`space` 暂停、`s` 停止、`+/-` 调速率、`Ctrl+↑/↓` 调并发）。
  - 把 `--demo` 改为走同一 `EventSink` 接口的本地模拟器。
  - **验收**：对本地假服务运行，界面计数与 `-summary-json` 一致；运行中屏幕无引擎直出杂乱文字；`--demo` 1 万条命中滚动流畅。
- **阶段 3：多任务并行、排队、冲突检查与总览**
  - 打通 `TaskManager` 多任务并行运行、并发上限排队、全局限速、输出路径冲突阻止、同主机/FD 警告、后台未读徽标与通知、总览多选批量控制、退出保护、256 MiB 原文内存预算。
  - **验收**：任务 A 运行时新建并启动任务 B 互不打断；上限 2 启动 3 个时第 3 个自动排队并在空位后自动启动；同 `-o` 路径被阻止。
- **阶段 4：结果分拣、重放、导出与任务对比**
  - 实现 `/` 筛选语法、分组 `g`、隐藏同类 `x`、标记 `m`、高命中率提示、OSC 52 复制 curl/原始请求/URL、单条重放（确认 + 差异）、JSONL/CSV（复用 `output::*`）/URL/Markdown 导出、失败输入导出字典、`--open` 只读 JSONL、双任务统计+命中差异对比。
  - **验收**：筛选/导出/curl 解析/双任务差异均有单元测试覆盖；导出 JSONL/CSV 与 CLI 一致。
- **阶段 5：CLI 全参数配置页与互通**
  - 实现 `TaskForm ⇄ argv`、`every_cli_argument_is_mapped` 自动校验测试、三栏表单、所有字段类型与文件选择器、后台防抖预演面板、`F6` 预演、模板、`i` 导入命令、`.rfuzz` 与 `.rfuzz-session` 读写、粘贴字典（Inline）。
  - **验收**：`every_cli_argument_is_mapped` 和 README 全示例往返测试通过；纯键盘和纯鼠标均可从空白完成配置并运行。
- **阶段 6：收尾与文档截图**
  - 检查 `i18n.rs` 无硬编码文案；更新 `README.md`、`README_CN.md`、`docs/tui-design.md` 与 `docs/tui-*.png` 截图。

---

## 6. 给 Codex 的硬性约束

- **严禁**新建或保留独立离线 `viewer/` crate，最终产物是单个 `rfuzz` 可执行文件。
- **严禁**通过子进程调用 `rfuzz` CLI 来“套壳”实现 TUI。
- **严禁**在视图代码里直接写 `Color::Rgb(...)` 或手工计算 Rect 坐标（继续遵守 `theme.rs` + `Layout`）。
- **严禁**修改任何现有 CLI 测试的断言以迁就改动；所有现有 CLI 测试必须原样通过。
- 允许新增依赖仅限 `shell-words`（以及可选的 ratatui 0.30 兼容多行编辑或开发依赖 `insta`）。
- 每个阶段单独提交一次，提交说明写清变更内容和验证命令。
