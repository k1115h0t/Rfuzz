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
    TOO_LARGE => "文件超过 1 MiB，请选择摘要", "File exceeds 1 MiB. Choose a summary";
    FORMAT => "请选择包含汇总数字的 Rfuzz 摘要 JSON", "Expected an Rfuzz summary JSON file";
    INVALID => "JSON 无效，行 / 列", "Invalid JSON at line / column";
    NOT_FOUND => "未找到文件或目录", "File or folder not found";
    DENIED => "没有读取权限", "Permission denied";
    CANNOT_READ => "读取失败，请检查路径", "Cannot read this path";
    START => "快速开始", "Quick start";
    GROUPS => "分组", "Groups";
    PREVIEW => "预览", "Preview";
    CHOOSE => "从目录中选择一份摘要 JSON", "Choose a local JSON summary";
    PASTE_HINT => "输入或粘贴本地文件路径", "Type or paste a local file path";
    DEMO_HINT => "用三份内置数据体验工作台", "Explore three built-in samples";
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
}
