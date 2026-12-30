//! All user-facing strings are paired at the point of declaration.
use clap::ValueEnum;
use std::env;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Lang {
    Zh,
    En,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label(pub &'static str, pub &'static str);

impl Lang {
    pub fn detect() -> Self {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|k| env::var(k).ok().filter(|s| !s.is_empty()))
            .or_else(sys_locale::get_locale)
            .unwrap_or_default();
        Self::from_locale(&locale)
    }
    fn from_locale(locale: &str) -> Self {
        if locale
            .split(['_', '-', '.'])
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("zh"))
        {
            Self::Zh
        } else {
            Self::En
        }
    }
    pub fn t(self, label: Label) -> &'static str {
        match self {
            Self::Zh => label.0,
            Self::En => label.1,
        }
    }
    pub fn other(self) -> Self {
        match self {
            Self::Zh => Self::En,
            Self::En => Self::Zh,
        }
    }
}

#[cfg(test)]
#[test]
fn locale_selects_ui_language() {
    for s in ["zh_CN.UTF-8", "zh", "ZH-tw", "zh-Hans-CN"] {
        assert_eq!(Lang::from_locale(s), Lang::Zh);
    }
    for s in ["C", "en_US.UTF-8", "zht", ""] {
        assert_eq!(Lang::from_locale(s), Lang::En);
    }
}

macro_rules! labels {
    ($($id:ident => $zh:literal, $en:literal;)+) => {
        $(pub const $id: Label=Label($zh,$en);)+
        #[cfg(test)]
        #[test]
        fn all_messages_have_two_translations() {
            for s in [$($id,)+] {
                assert!(!s.0.trim().is_empty() && !s.1.trim().is_empty() && s.1.is_ascii(),"{s:?}");
            }
        }
    };
}

labels! {
    TERMINAL => "请在交互式终端中打开工作台", "The workspace requires an interactive terminal";
    SMALL => "窗口太小，请调整到至少 60x16", "Resize to at least 60x16";
    LOCAL => "离线", "Offline";
    TASKS => "任务", "Tasks";
    OVERVIEW => "总览", "Overview";
    DRAFT => "草稿", "Draft";
    IMPORTED => "已导入", "Imported";
    SAMPLE => "演示", "Demo";
    UNTITLED => "未命名草稿", "Untitled";
    NEED_FILE => "请选择摘要文件", "Choose a summary";
    EMPTY => "暂无任务，按 n 新建或按 D 体验演示", "No tasks. Press n to create or D for a demo";
    SETUP => "配置", "Setup";
    RESULTS => "结果", "Results";
    ERRORS => "错误", "Errors";
    LOGS => "日志", "Logs";
    NAME => "名称", "Name";
    SOURCE => "来源", "Source";
    STATUS => "状态", "Status";
    PROGRESS => "进度", "Progress";
    COUNT => "数量", "Count";
    SHARE => "占比", "Share";
    METRIC => "指标", "Metric";
    TOTAL => "总计", "Total";
    DONE => "已完成", "Completed";
    REQUESTS => "请求数", "Requests";
    MATCHED => "命中", "Matched";
    FILTERED => "已过滤", "Filtered";
    SKIPPED => "已跳过", "Skipped";
    TIMEOUT => "超时", "Timeout";
    DNS => "域名解析", "DNS";
    CONNECT => "连接", "Connection";
    TLS => "安全连接", "TLS";
    REDIRECT => "重定向", "Redirect";
    FD => "文件描述符", "File descriptors";
    REQUEST => "请求构造", "Request build";
    OTHER => "其他", "Other";
    NO_ERRORS => "这份摘要没有错误", "No errors recorded";
    NO_BREAKDOWN => "摘要未包含错误分类", "No error breakdown in this summary";
    NO_DATA => "暂无数据，按 1 选择来源或按 D 体验演示", "No data. Press 1 for setup or D for a demo";
    DETAIL => "详情", "Details";
    OF_TOTAL => "占总计的比例", "Share of total";
    OF_REQUESTS => "占请求数的比例", "Share of requests";
    OF_ERRORS => "占错误数的比例", "Share of errors";
    CREATED => "已创建本地草稿", "Local draft created";
    LOADED => "已导入摘要", "Summary imported";
    RELOADED => "已刷新本地摘要", "Local summary refreshed";
    RENAMED => "已重命名", "Task renamed";
    CLONED => "已复制为草稿", "Copied to draft";
    COPY => "副本", "Copy";
    BAD_NAME => "请输入有效名称", "Enter a valid name";
    BAD_INPUT => "请输入单行文字，检查长度和格式", "Use a single line and check the length";
    DELETED => "已移除，5 秒内按 u 撤销", "Removed. Press u within 5s to undo";
    RESTORED => "已恢复任务", "Task restored";
    NO_UNDO => "暂时没有可恢复的任务", "No recent removal";
    NO_TASK => "请先选择任务", "Select a task first";
    NEED_DATA => "请先打开一份摘要", "Open a summary first";
    LOCAL_ONLY => "仅适用于本地文件", "Requires a local file";
    KEEP_FILES => "只从工作台移除，源文件不变", "Remove from this workspace only. Source files stay intact";
    QUIT_TITLE => "退出工作台？", "Quit this workspace?";
    QUIT_HINT => "退出将丢弃未保存的更改", "Unsaved changes will be lost";
    CONFIRM => "确认", "Confirm";
    CANCEL => "取消", "Cancel";
    BACK => "返回", "Back";
    GLOBAL => "全局", "Global";
    TASK => "任务", "Task";
    NAV => "导航", "Navigation";
    NEW => "新建任务", "New task";
    BLANK => "空白草稿", "Blank draft";
    CLONE => "复制为草稿", "Duplicate as draft";
    OPEN => "打开本地摘要", "Open summary";
    PATH => "输入文件路径", "Type a path";
    DEMO => "载入演示工作台", "Load demo workspace";
    RENAME => "重命名", "Rename";
    REMOVE => "移除任务", "Remove task";
    UNDO => "撤销移除", "Undo removal";
    RELOAD => "刷新摘要", "Reload file";
    PREVIOUS => "上一任务", "Previous task";
    NEXT => "下一任务", "Next task";
    UP => "上移任务", "Move task up";
    DOWN => "下移任务", "Move task down";
    COLLAPSE => "折叠或展开侧栏", "Toggle sidebar";
    FOCUS => "切换焦点", "Switch focus";
    LANGUAGE => "切换语言", "Switch language";
    THEME => "切换主题", "Cycle theme";
    ASCII => "切换 ASCII 符号", "Toggle ASCII";
    AUTO => "自动", "Auto";
    DARK => "深色", "Dark";
    LIGHT => "浅色", "Light";
    QUIT => "退出", "Quit";
    PALETTE => "命令", "Commands";
    HELP => "帮助", "Help";
    MENU => "任务操作", "Task actions";
    ENTER => "打开", "Open";
    MOVE => "移动", "Move";
    SEARCH => "搜索命令", "Search commands";
    NO_ACTIONS => "没有匹配的命令", "No matching commands";
    FOLDER => "目录", "Folder";
    PARENT => "上级", "Parent";
    FILTER => "筛选", "Filter";
    NO_FILES => "无匹配文件，可按 p 输入路径", "No matches. Press p to enter a path";
    TOO_MANY => "仅显示前 4096 项", "Showing the first 4096 entries";
    NOT_FILE => "请选择本地普通文件", "Choose a regular local file";
    TOO_LARGE => "文件超过 1 MiB 限制", "File exceeds the 1 MiB limit";
    FORMAT => "请选择包含汇总数字的 Rfuzz 摘要 JSON", "Expected an Rfuzz summary JSON file";
    INVALID => "JSON 无效，行 / 列", "Invalid JSON at line / column";
    NOT_FOUND => "未找到文件或目录", "File or folder not found";
    DENIED => "没有读取权限", "Permission denied";
    CANNOT_READ => "读取失败，请检查路径", "Cannot read this path";
    START => "快速开始", "Quick start";
    PREVIEW => "预览", "Preview";
    CHOOSE => "浏览 JSON 或 JSONL 摘要", "Browse JSON or JSONL";
    PASTE_HINT => "输入或粘贴本地文件路径", "Type or paste a path";
    DEMO_HINT => "用三份内置数据体验工作台", "Three local samples";
    RENAME_HINT => "更改侧栏中的任务名称", "Change this task's name";
    READ_ONLY => "只读汇总数字，源文件不变", "Aggregate counts only. Source files stay intact";
    EDGE => "已到列表边界", "Already at the edge";
    EVENT => "事件", "Event";
    TIME => "时间", "Time";
    SHORT_NEW => "新建", "New";
    SHORT_PATH => "路径", "Path";
    SHORT_LANG => "English", "Chinese";
    SHORT_FOCUS => "焦点", "Focus";
    SHORT_REMOVE => "移除", "Remove";
    SHORT_THEME => "主题", "Theme";
    SHORT_RENAME => "改名", "Rename";
    SHORT_RELOAD => "刷新", "Reload";
    PLAYING => "播放中", "Playing";
    PAUSED => "已暂停", "Paused";
    STOPPED => "已停止", "Stopped";
    SIMULATED => "演示数据由本地生成，不会发送请求", "Synthetic counts generated locally. No network requests";
    PAUSE => "暂停或继续演示", "Pause or resume demo";
    STOP => "停止演示", "Stop demo";
    FASTER => "提高播放倍速", "Faster playback";
    SLOWER => "降低播放倍速", "Slower playback";
    RESTART => "从头播放新副本", "Replay as a new copy";
    DEMO_ONLY => "仅适用于演示任务", "Only available for demos";
    PLAY_FIRST => "请先播放演示", "Start a demo first";
    DEMO_EXIT => "退出将停止演示并丢弃未保存的更改", "Quit to stop demos and discard unsaved changes";
    STOP_HINT => "停止演示后保留当前数字", "Stop the demo and keep the current numbers";
    SHORT_PAUSE => "暂停", "Pause";
    SHORT_RESUME => "继续", "Resume";
    SHORT_STOP => "停止", "Stop";
    SPEED => "播放速度", "Playback";
    RATE => "速率", "Rate";
    ELAPSED => "用时", "Elapsed";
    REMAIN => "剩余", "ETA";
    HISTORY => "最近 60 秒", "Last 60 seconds";
    TIMELINE => "逐秒累计", "Cumulative counts by second";
    ORDER => "侧栏顺序", "Sidebar order";
    MARK => "标记或取消标记", "Toggle selection";
    MARKED => "已选", "Selected";
    SORT => "下一个排序字段", "Next sort column";
    SORT_BACK => "上一个排序字段", "Previous sort column";
    SORT_SHORT => "排序", "Sort";
    MARK_SHORT => "多选", "Mark";
    PAUSE_ALL => "暂停或继续全部演示", "Pause or resume all demos";
    WAITING => "排队中", "Queued";
    WAIT_TURN => "等待演示播放位置", "Waiting for a playback slot";
    LIMIT => "同时播放上限", "Demo playback limit";
    ONLY_OVERVIEW => "按 0 返回总览后使用", "Press 0 to return to the overview";
    BAD_LIMIT => "请输入 1 至 16 的整数", "Enter a number from 1 to 16";
    SUMMARY_RATE => "合计", "Combined";
    CONFLICT => "请只选择演示任务", "Select only demo tasks";
    MILESTONE => "演示进度", "Demo progress";
    COMPARE => "对比摘要", "Compare summaries";
    SHORT_COMPARE => "对比", "Compare";
    SWAP => "交换", "Swap";
    CHANGE => "差值", "Change";
    PERCENT => "变化率", "Relative";
    BASELINE => "选择基准摘要", "Choose a baseline";
    CURRENT => "当前", "Current";
    BASE => "基准", "Base";
    COMPARE_HINT => "用 m 标记两项，或选择一份已有摘要", "Mark two rows with m or select an existing summary";
    DUPLICATE => "请为基准选择不同的文件", "Choose a different baseline file";
    FROZEN => "已固定打开对比时的数值", "Values are fixed at the time of comparison";
    TOO_MANY_ROWS => "每个文件最多 1,024 份摘要", "Limit of 1,024 summaries per file";
    ONE_BASE => "请用一份摘要作基准", "Choose one summary for the baseline";
    EXPORT => "导出汇总", "Export totals";
    SHORT_EXPORT => "导出", "Export";
    EXPORT_HINT => "输入文件名，按 Tab 切换 JSONL、CSV 或 Markdown", "Type a filename. Tab switches JSONL, CSV and Markdown";
    SAVED => "已保存", "Saved";
    BAD_WRITE => "无法写入，请检查路径和权限", "Could not write. Check the path and permissions";
    OVERWRITE => "覆盖已有文件？", "Replace existing file?";
    PROTECTED => "不能覆盖已打开的源文件", "Cannot replace a source file in this workspace";
    WRONG_EXT => "请输入扩展名 .jsonl、.csv 或 .md", "Use a .jsonl, .csv or .md extension";
    NO_EXPORT => "请选择已有数据的任务", "Select tasks that have data";
    FOR_EXPORT => "仅保存汇总数字，不含源路径和原文", "Counts only. No paths or raw data";
    FILE_PATH => "文件路径", "File path";
    FORMAT_SWITCH => "格式", "Format";
    SAVE_SESSION => "保存会话", "Save session";
    RESTORE_SESSION => "打开会话", "Open session";
    SAVE_SHORT => "保存", "Save";
    RESTORE_SHORT => "会话", "Session";
    SESSION_HINT => "保存任务名称、顺序和本地文件路径，不含结果", "Stores names, order and local paths. No results";
    SESSION_EXT => "请使用 .rfuzz-session 后缀", "Use the .rfuzz-session extension";
    SESSION_COUNT => "每份会话可包含 1 到 1,024 个任务", "A session holds 1 to 1,024 tasks";
    BAD_SESSION => "无法识别会话，请检查内容和版本", "Invalid session format or version";
    FROM_SESSION => "已从会话恢复为草稿", "Restored as a draft";
    SESSION_OPENED => "已恢复草稿。进入任务后再选择读取或播放", "Drafts restored. Open a task to load data or play a demo";
    SESSION_CHOOSE => "选择 .rfuzz-session 会话文件", "Choose a .rfuzz-session file";
    OPEN_DRAFTS => "按原有顺序追加草稿，文件需手动读取", "Append drafts in order. Files load on demand";
    SAVE_EXIT => "保存会话后返回工作台", "Save session and return";
    PLAY_SAMPLE => "播放内置演示", "Play built-in demo";
    PLAY_SHORT => "播放", "Play";
    READY_SAMPLE => "F5 播放内置演示", "F5 Play demo";
    READY_FILE => "r 读取本地摘要", "r Load local file";
    SAMPLE_DRAFT_ONLY => "请选择内置演示的草稿", "Choose a draft for a built-in demo";
    PICK_TASK => "选择操作", "Choose an action";
    WORKSPACE => "工作台", "Workspace";
    HOW_IT_WORKS => "操作提示", "How it works";
    TIP_OPEN => "用上下键预览，按 Enter 导入选中的摘要。", "Preview with Up or Down. Press Enter to import.";
    TIP_PATH => "支持带空格的路径。粘贴后按 Enter 确认。", "Paths may contain spaces. Press Enter to confirm.";
    TIP_DEMO => "三份虚构数据在本地播放。按空格暂停，按 0 回到总览。", "Three local samples. Space pauses a demo. Press 0 for the overview.";
    TIP_SESSION => "恢复任务名称和来源。选中草稿后，按 r 读取文件或按 F5 播放演示。", "Restore names and sources. In a draft, press r to read a file or F5 to play a demo.";
    TIP_NAME => "名称只显示在工作台中。按 Ctrl+U 可清空输入。", "This label is local to your workspace. Ctrl+U clears the field.";
    TIP_CLONE => "复制名称和来源，新草稿保持空白。原任务继续保留。", "Keep this task and start a draft with its name and source.";
    TIP_SAVE => "会话文件包含本地路径。保存汇总数字请用 e 导出。", "Session files include local paths. Use e to export totals separately.";
    TIP_PALETTE => "输入中文、英文或快捷键查找命令。", "Search by Chinese or English name, or shortcut.";
    TIP_RELOAD => "只刷新当前记录。读取失败时会保留上次的数字。", "Reload this record. If reading fails, the previous counts stay intact.";
    TIP_RESULTS => "按 Enter 查看完整数字，按 3 查看错误分类。", "Enter shows the full number. Press 3 for error categories.";
    TIP_COMPARE => "选择一份基准摘要。对比时数字固定，按 s 交换两边。", "Pick a baseline. Counts stay fixed. Press s to swap sides.";
    TIP_EXPORT => "按 Tab 切换 JSONL、CSV 或 Markdown。导出前可更改路径。", "Use Tab to select JSONL, CSV or Markdown. Edit the path before saving.";
    TIP_PLAY => "播放固定的虚构数据。可随时暂停或切换任务。", "Play fictional sample data. Pause or switch tasks at any time.";
    SESSION_TYPE => "会话文件", "Session file";
    FORMAT_TYPES => "支持的文件", "Supported files";
    FILE_NOTE => "单个文件最大 1 MiB", "Up to 1 MiB per file";
    JSONL_NOTE => "每行一份摘要", "One summary per line";
    JSON_NOTE => "单份摘要", "One summary";
    TIP_PICK => "选择来源或打开会话", "Select a source or open a session";
    TIP_CONFIG => "管理名称、来源和导出", "Manage the source and task";
    RESULTS_HINT => "查看汇总数字", "Review the totals";
    COMPARE_LINE => "比较两份摘要", "Compare two snapshots";
    EXPORT_LINE => "JSONL、CSV 或 Markdown", "JSONL, CSV or Markdown";
    CLONE_LINE => "仅复制名称和来源", "Name and source only";
    SESSION_LINE => "保存顺序、名称和来源", "Names, order and paths";
    PALETTE_LINE => "用中文或英文搜索", "Search in EN or ZH";
    FILE_LINE => "刷新当前记录", "Refresh this record";
    LOAD_LINE => "按原有顺序恢复草稿", "Restore draft order";
    EDIT_TIP => "Ctrl+U 清空输入   Enter 确认   Esc 返回", "Ctrl+U Clear   Enter Confirm   Esc Back";
    CONFIRM_TIP => "左右键切换选项   Enter 确认   Esc 返回", "Left/Right Choose   Enter Confirm   Esc Back";
    COMPARE_TIP => "上下键选指标   s 交换   Enter 详情   Esc 返回", "Up/Down Move   s Swap   Enter Details   Esc Back";
    MENU_TIP => "上下键移动   Enter 选择   Esc 返回", "Up/Down Move   Enter Select   Esc Back";
    ROW_FORMAT => "以下行号缺少有效的汇总数字", "Invalid aggregate counts on line";
    LOADING => "加载中", "Loading";
    PRECHECKING => "预检查", "Precheck";
    RUNNING => "运行中", "Running";
    STOPPING => "停止中", "Stopping";
    FAILED => "失败", "Failed";
    LIVE_MODE => "工作台", "Workbench";
    RUN_TASK => "启动任务", "Run task";
    DRY_RUN => "安全预演", "Dry run";
    IMPORT_CMD => "导入 CLI 命令", "Import CLI command";
    COPY_CMD => "复制 CLI 命令", "Copy CLI command";
    FILTER_HITS => "筛选命中", "Filter hits";
    GROUP_HITS => "按响应分组", "Group similar";
    HIDE_SIMILAR => "隐藏同类响应", "Hide similar";
    COPY_CURL => "复制为 curl", "Copy as curl";
    COPY_URL => "复制 URL", "Copy URL";
    REPLAY_HIT => "重放此请求", "Replay request";
    ZOOM_DETAIL => "全屏详情", "Zoom detail";
    LAUNCH_TITLE => "确认启动任务？", "Start this task?";
    AUTH_REMINDER => "请确认目标主机在你的明确授权范围内。", "Confirm these targets are within your authorized scope.";
    FROZEN_NOTE => "任务配置已冻结，按 c 复制为新草稿后修改", "Config is frozen. Press c to clone as a new draft";
    COPIED => "已复制到剪贴板 (OSC 52)", "Copied to clipboard (OSC 52)";
    CONFLICT_OUT => "输出路径与其他运行/排队任务冲突", "Output path conflicts with another active/queued task";
    CLUSTERS => "响应聚类", "Response clusters";
    REQ_TAB => "请求", "Request";
    RESP_TAB => "响应", "Response";
    INFO_TAB => "信息", "Info";
    TEMPLATE_DIR => "模板：目录扫描", "Template: Dir scan";
    TEMPLATE_PARAM => "模板：参数探测", "Template: Param fuzz";
    IMPORT_OK => "已从 CLI 命令导入任务", "Imported task from CLI command";
    PLAN_DONE => "预演完成，已写入日志页", "Dry-run plan written to Logs tab";
    REPLAY_TITLE => "重放请求？", "Replay this request?";
    REPLAY_DONE => "重放完成", "Replay finished";
    UNSAVED_HITS => "结果尚未保存，按 e 导出", "Results not saved. Press e to export";
    HIGH_HIT_WARN => "命中率超过 80%，可能缺少过滤条件（按 g 分组或 X 隐藏同类）", "Hit rate > 80%. Press g to group or X to hide similar";
    GROUPS => "分组", "Groups";
    PLAN_PREVIEW => "预演", "Dry-Run";
    EST_REQUESTS => "预计请求", "Est. requests";
    MODE_SCHED => "模式/调度", "Mode/Schedule";
    TARGET_HOSTS => "目标主机", "Target hosts";
    FIRST_REQ => "首个请求", "First request";
    NOT_READY => "配置尚未就绪", "Config incomplete";
    SETUP_HINT => "左右键切分组，Enter 编辑，F5 启动", "Left/Right group, Enter edit, F5 run";
    RAW_MISSING => "原文未保存或已释放，按 r 可重放获取", "Raw unavailable. Press r to replay";
    REPLAYED_NOTE => "已通过重放代理发送", "Replayed via replay-proxy";
    OUT_FILE => "输出文件", "Output file";
    OUT_MEMORY => "未设置（仅保留在界面）", "Not set (kept in TUI)";
    SCHED_LABEL => "调度", "Schedule";
    SCHED_QUEUE => "已达并发任务上限，将进入排队", "At concurrency limit, will queue";
    SCHED_NOW => "立即开始", "Start immediately";
    UNLIMITED => "不限", "unlimited";
    CONC_SHORT => "并发", "Workers";
}
