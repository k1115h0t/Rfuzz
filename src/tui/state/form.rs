//! CLI-parity task configuration form, bidirectional argv conversion, and shell quoting.
use std::sync::Arc;

use anyhow::{anyhow, Result};
use clap::{CommandFactory, Parser};

use crate::cli::{
    normalize_ffuf_style_args, Cli, ModeArg, OutputFormatArg, ScheduleArg, SetModeArg,
    DEFAULT_BODY_PREVIEW_BYTES, DEFAULT_MAX_BODY_BYTES,
};
use crate::config::Config;
use crate::input::wordlist::{WordlistSource, WordlistSpec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormGroup {
    Target,
    Wordlists,
    MatchFilter,
    Execution,
    Precheck,
    Stop,
    Output,
    Network,
}

impl FormGroup {
    pub const ALL: [Self; 8] = [
        Self::Target,
        Self::Wordlists,
        Self::MatchFilter,
        Self::Execution,
        Self::Precheck,
        Self::Stop,
        Self::Output,
        Self::Network,
    ];

    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Target => ("目标", "Target"),
            Self::Wordlists => ("字典", "Wordlists"),
            Self::MatchFilter => ("匹配与过滤", "Match & Filter"),
            Self::Execution => ("性能与调度", "Execution"),
            Self::Precheck => ("预检查", "Precheck"),
            Self::Stop => ("命中停止", "Stop Scope"),
            Self::Output => ("输出", "Output"),
            Self::Network => ("网络与响应", "Network & Body"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Path,
    Bool,
    Choice(&'static [&'static str]),
    List,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldDef {
    pub id: &'static str,
    pub group: FormGroup,
    pub label: (&'static str, &'static str),
    pub kind: FieldKind,
    pub hint: (&'static str, &'static str),
}

pub const FORM_FIELDS: &[FieldDef] = &[
    // Target
    FieldDef { id: "url", group: FormGroup::Target, label: ("URL 模板 (-u)", "URL template (-u)"), kind: FieldKind::Text, hint: ("例: https://example.com/FUZZ", "e.g. https://example.com/FUZZ") },
    FieldDef { id: "request", group: FormGroup::Target, label: ("Burp 原始请求 (-request)", "Raw request file (-request)"), kind: FieldKind::Path, hint: ("与 -u 二选一", "Alternative to -u") },
    FieldDef { id: "request_proto", group: FormGroup::Target, label: ("原始请求协议", "Raw request proto"), kind: FieldKind::Choice(&["https", "http"]), hint: ("仅对 -request 生效", "Only for -request") },
    FieldDef { id: "method", group: FormGroup::Target, label: ("HTTP 方法 (-X)", "HTTP method (-X)"), kind: FieldKind::Choice(&["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"]), hint: ("默认 GET", "Default GET") },
    FieldDef { id: "headers", group: FormGroup::Target, label: ("请求头 (-H)", "Headers (-H)"), kind: FieldKind::List, hint: ("逗号或换行分隔，如 Key: Val", "Comma/newline separated, e.g. Key: Val") },
    FieldDef { id: "data", group: FormGroup::Target, label: ("请求体 (-d)", "Request body (-d)"), kind: FieldKind::Text, hint: ("支持 FUZZ 或 ${{KEY}}$ 占位符", "Supports FUZZ or ${{KEY}}$") },
    FieldDef { id: "cookies", group: FormGroup::Target, label: ("Cookie (-b)", "Cookies (-b)"), kind: FieldKind::List, hint: ("多项用 ; 或换行分隔", "Separate multiple items") },
    // Wordlists
    FieldDef { id: "wordlists", group: FormGroup::Wordlists, label: ("字典列表 (-w)", "Wordlists (-w)"), kind: FieldKind::List, hint: ("path:KEYWORD，多项换行分隔，Ctrl+O 选文件", "path:KEYWORD, Ctrl+O browse") },
    FieldDef { id: "inline_words", group: FormGroup::Wordlists, label: ("粘贴字典内容 (inline:FUZZ)", "Inline words (inline:FUZZ)"), kind: FieldKind::Text, hint: ("逗号分隔直接内联测试，如 admin,login,api", "Comma-separated inline values") },
    FieldDef { id: "mode", group: FormGroup::Wordlists, label: ("组合模式 (-mode)", "Mode (-mode)"), kind: FieldKind::Choice(&["clusterbomb", "pitchfork", "sniper"]), hint: ("sniper 当前等同 pitchfork", "sniper currently maps to pitchfork") },
    FieldDef { id: "order", group: FormGroup::Wordlists, label: ("生成顺序 (-order)", "Order (-order)"), kind: FieldKind::Text, hint: ("如 USER,PASS,TARGET", "e.g. USER,PASS,TARGET") },
    FieldDef { id: "extensions", group: FormGroup::Wordlists, label: ("扩展名 (-e)", "Extensions (-e)"), kind: FieldKind::Text, hint: ("如 .php,.bak", "e.g. .php,.bak") },
    FieldDef { id: "ignore_wordlist_comments", group: FormGroup::Wordlists, label: ("忽略注释行 (-ic)", "Ignore comments (-ic)"), kind: FieldKind::Bool, hint: ("忽略 # 开头行", "Skip lines starting with #") },
    FieldDef { id: "encoders", group: FormGroup::Wordlists, label: ("编码链 (-enc)", "Encoders (-enc)"), kind: FieldKind::List, hint: ("如 DIR:urlencode", "e.g. DIR:urlencode") },
    FieldDef { id: "budget_requests", group: FormGroup::Wordlists, label: ("最大请求预算", "Request budget"), kind: FieldKind::Text, hint: ("留空不限", "Empty for unlimited") },
    // Match & Filter
    FieldDef { id: "match_status", group: FormGroup::MatchFilter, label: ("匹配状态码 (-mc)", "Match status (-mc)"), kind: FieldKind::Text, hint: ("如 200,204,301-302 或 all", "e.g. 200,301-302 or all") },
    FieldDef { id: "filter_status", group: FormGroup::MatchFilter, label: ("过滤状态码 (-fc)", "Filter status (-fc)"), kind: FieldKind::Text, hint: ("如 404,403", "e.g. 404,403") },
    FieldDef { id: "match_size", group: FormGroup::MatchFilter, label: ("匹配大小 (-ms)", "Match size (-ms)"), kind: FieldKind::Text, hint: ("字节数或范围", "Bytes or range") },
    FieldDef { id: "filter_size", group: FormGroup::MatchFilter, label: ("过滤大小 (-fs)", "Filter size (-fs)"), kind: FieldKind::Text, hint: ("如 0 或 120-130", "e.g. 0 or 120-130") },
    FieldDef { id: "match_words", group: FormGroup::MatchFilter, label: ("匹配词数 (-mw)", "Match words (-mw)"), kind: FieldKind::Text, hint: ("词数或范围", "Word count or range") },
    FieldDef { id: "filter_words", group: FormGroup::MatchFilter, label: ("过滤词数 (-fw)", "Filter words (-fw)"), kind: FieldKind::Text, hint: ("词数或范围", "Word count or range") },
    FieldDef { id: "match_lines", group: FormGroup::MatchFilter, label: ("匹配行数 (-ml)", "Match lines (-ml)"), kind: FieldKind::Text, hint: ("行数或范围", "Line count or range") },
    FieldDef { id: "filter_lines", group: FormGroup::MatchFilter, label: ("过滤行数 (-fl)", "Filter lines (-fl)"), kind: FieldKind::Text, hint: ("行数或范围", "Line count or range") },
    FieldDef { id: "match_regex", group: FormGroup::MatchFilter, label: ("匹配正则 (-mr)", "Match regex (-mr)"), kind: FieldKind::List, hint: ("读取响应 body", "Reads response body") },
    FieldDef { id: "filter_regex", group: FormGroup::MatchFilter, label: ("过滤正则 (-fr)", "Filter regex (-fr)"), kind: FieldKind::List, hint: ("读取响应 body", "Reads response body") },
    FieldDef { id: "match_header_regex", group: FormGroup::MatchFilter, label: ("匹配响应头 (-mhr)", "Match header regex (-mhr)"), kind: FieldKind::List, hint: ("不读取 body", "Header-only, skips body") },
    FieldDef { id: "filter_header_regex", group: FormGroup::MatchFilter, label: ("过滤响应头 (-fhr)", "Filter header regex (-fhr)"), kind: FieldKind::List, hint: ("不读取 body", "Header-only, skips body") },
    FieldDef { id: "match_time", group: FormGroup::MatchFilter, label: ("匹配耗时 (-mt)", "Match time (-mt)"), kind: FieldKind::Text, hint: ("毫秒，如 >100", "ms, e.g. >100") },
    FieldDef { id: "filter_time", group: FormGroup::MatchFilter, label: ("过滤耗时 (-ft)", "Filter time (-ft)"), kind: FieldKind::Text, hint: ("毫秒，如 <50", "ms, e.g. <50") },
    FieldDef { id: "matcher_mode", group: FormGroup::MatchFilter, label: ("匹配组合 (-mmode)", "Matcher mode (-mmode)"), kind: FieldKind::Choice(&["or", "and"]), hint: ("默认 or", "Default or") },
    FieldDef { id: "filter_mode", group: FormGroup::MatchFilter, label: ("过滤组合 (-fmode)", "Filter mode (-fmode)"), kind: FieldKind::Choice(&["or", "and"]), hint: ("默认 or", "Default or") },
    // Execution
    FieldDef { id: "concurrency", group: FormGroup::Execution, label: ("并发数 (-t)", "Concurrency (-t)"), kind: FieldKind::Text, hint: ("默认 20，运行中可调", "Default 20, live adjustable") },
    FieldDef { id: "rate", group: FormGroup::Execution, label: ("速率限制 (-rate)", "Rate limit (-rate)"), kind: FieldKind::Text, hint: ("每秒请求数，0 不限", "req/s, 0 unlimited") },
    FieldDef { id: "timeout_secs", group: FormGroup::Execution, label: ("超时秒数 (-timeout)", "Timeout secs (-timeout)"), kind: FieldKind::Text, hint: ("默认 10", "Default 10") },
    FieldDef { id: "delay", group: FormGroup::Execution, label: ("请求延迟 (-p)", "Delay (-p)"), kind: FieldKind::Text, hint: ("如 0.1 或 0.1-0.5", "e.g. 0.1 or 0.1-0.5") },
    FieldDef { id: "schedule", group: FormGroup::Execution, label: ("调度策略 (-schedule)", "Schedule (-schedule)"), kind: FieldKind::Choice(&["default", "rotate-window"]), hint: ("多目标推荐 rotate-window", "rotate-window for multi-target") },
    FieldDef { id: "target_key", group: FormGroup::Execution, label: ("轮转目标键 (-target-key)", "Target key (-target-key)"), kind: FieldKind::Text, hint: ("如 TARGET", "e.g. TARGET") },
    FieldDef { id: "target_window", group: FormGroup::Execution, label: ("轮转窗口 (-target-window)", "Target window"), kind: FieldKind::Text, hint: ("默认 100", "Default 100") },
    FieldDef { id: "target_burst", group: FormGroup::Execution, label: ("单目标突发 (-target-burst)", "Target burst"), kind: FieldKind::Text, hint: ("默认 3", "Default 3") },
    // Precheck
    FieldDef { id: "precheck", group: FormGroup::Precheck, label: ("预检查开关 (-precheck)", "Precheck (-precheck)"), kind: FieldKind::Choice(&["on", "off"]), hint: ("默认 on", "Default on") },
    FieldDef { id: "precheck_key", group: FormGroup::Precheck, label: ("预检查目标键 (-precheck-key)", "Precheck key"), kind: FieldKind::Text, hint: ("如 TARGET", "e.g. TARGET") },
    FieldDef { id: "precheck_report_only", group: FormGroup::Precheck, label: ("仅报告不跳过", "Report only"), kind: FieldKind::Bool, hint: ("-precheck-report-only", "-precheck-report-only") },
    FieldDef { id: "precheck_attempts", group: FormGroup::Precheck, label: ("轮询次数", "Attempts"), kind: FieldKind::Text, hint: ("默认 3", "Default 3") },
    FieldDef { id: "precheck_timeout_secs", group: FormGroup::Precheck, label: ("预检查超时秒数", "Precheck timeout"), kind: FieldKind::Text, hint: ("默认 3", "Default 3") },
    // Stop
    FieldDef { id: "stop_scope", group: FormGroup::Stop, label: ("停止分组键 (-stop-scope)", "Stop scope (-stop-scope)"), kind: FieldKind::List, hint: ("如 TARGET 或 TARGET,USER", "e.g. TARGET or TARGET,USER") },
    FieldDef { id: "stop_on_match", group: FormGroup::Stop, label: ("命中停止阈值 (-stop-on-match)", "Stop on match"), kind: FieldKind::Text, hint: ("每组命中 N 次后跳过剩余", "Stop scope after N hits") },
    // Output
    FieldDef { id: "output", group: FormGroup::Output, label: ("输出文件 (-o)", "Output file (-o)"), kind: FieldKind::Path, hint: ("留空则只在界面保存", "Empty keeps hits in TUI only") },
    FieldDef { id: "output_format", group: FormGroup::Output, label: ("输出格式 (-of)", "Output format (-of)"), kind: FieldKind::Choice(&["console", "jsonl", "csv"]), hint: ("默认 console", "Default console") },
    FieldDef { id: "silent", group: FormGroup::Output, label: ("仅输出 URL (-s)", "Silent URLs (-s)"), kind: FieldKind::Bool, hint: ("仅影响 console 输出", "Affects console output") },
    FieldDef { id: "output_directory", group: FormGroup::Output, label: ("原文保存目录 (-od)", "Raw output dir (-od)"), kind: FieldKind::Path, hint: ("保存命中请求/响应原文", "Save raw request/response") },
    FieldDef { id: "error_log", group: FormGroup::Output, label: ("错误日志 (-error-log)", "Error log (-error-log)"), kind: FieldKind::Path, hint: ("JSONL 失败记录", "Failed payload JSONL") },
    FieldDef { id: "summary_json", group: FormGroup::Output, label: ("摘要 JSON (-summary-json)", "Summary JSON"), kind: FieldKind::Path, hint: ("结束时写入汇总", "Write end-of-run summary") },
    FieldDef { id: "no_progress", group: FormGroup::Output, label: ("关闭进度条 (-no-progress)", "No progress (CLI only)"), kind: FieldKind::Bool, hint: ("仅 CLI 显示有效", "CLI display only") },
    // Network & Body & Reserved
    FieldDef { id: "proxy", group: FormGroup::Network, label: ("代理 (-x)", "Proxy (-x)"), kind: FieldKind::Text, hint: ("如 http://127.0.0.1:8080", "e.g. http://127.0.0.1:8080") },
    FieldDef { id: "replay_proxy", group: FormGroup::Network, label: ("重放代理 (-replay-proxy)", "Replay proxy"), kind: FieldKind::Text, hint: ("命中自动重放，也支持 b 手动重放", "Auto & manual b replay") },
    FieldDef { id: "follow_redirects", group: FormGroup::Network, label: ("跟随重定向 (-r)", "Follow redirects (-r)"), kind: FieldKind::Bool, hint: ("默认关闭", "Default off") },
    FieldDef { id: "raw_uri", group: FormGroup::Network, label: ("禁止 URI 编码 (-raw)", "Raw URI (-raw)"), kind: FieldKind::Bool, hint: ("默认关闭", "Default off") },
    FieldDef { id: "http2", group: FormGroup::Network, label: ("强制 HTTP/2 (-http2)", "Force HTTP/2 (-http2)"), kind: FieldKind::Bool, hint: ("默认关闭", "Default off") },
    FieldDef { id: "ssl_verify", group: FormGroup::Network, label: ("证书校验 (-ssl-verify)", "SSL verify"), kind: FieldKind::Choice(&["off", "on"]), hint: ("默认 off", "Default off") },
    FieldDef { id: "keepalive", group: FormGroup::Network, label: ("Keep-alive (-keepalive)", "Keep-alive"), kind: FieldKind::Choice(&["on", "off"]), hint: ("默认 on", "Default on") },
    FieldDef { id: "dns_cache", group: FormGroup::Network, label: ("DNS 缓存 (-dns-cache)", "DNS cache"), kind: FieldKind::Choice(&["on", "off"]), hint: ("默认 on", "Default on") },
    FieldDef { id: "dns_cache_ttl_secs", group: FormGroup::Network, label: ("DNS TTL 秒", "DNS cache TTL"), kind: FieldKind::Text, hint: ("默认 300", "Default 300") },
    FieldDef { id: "dns_negative_cache_ttl_secs", group: FormGroup::Network, label: ("DNS 失败缓存 TTL", "DNS negative TTL"), kind: FieldKind::Text, hint: ("默认 30", "Default 30") },
    FieldDef { id: "dns_max_concurrent", group: FormGroup::Network, label: ("DNS 最大并发", "DNS max concurrent"), kind: FieldKind::Text, hint: ("默认 64", "Default 64") },
    FieldDef { id: "client_cert", group: FormGroup::Network, label: ("客户端证书 (-cc)", "Client cert (-cc)"), kind: FieldKind::Path, hint: ("与 -ck 成对", "Pair with -ck") },
    FieldDef { id: "client_key", group: FormGroup::Network, label: ("客户端私钥 (-ck)", "Client key (-ck)"), kind: FieldKind::Path, hint: ("与 -cc 成对", "Pair with -cc") },
    FieldDef { id: "ignore_body", group: FormGroup::Network, label: ("忽略响应体 (-ignore-body)", "Ignore body"), kind: FieldKind::Bool, hint: ("只保留状态码与头", "Status & headers only") },
    FieldDef { id: "max_body_bytes", group: FormGroup::Network, label: ("最大响应体字节 (-max-body)", "Max body bytes"), kind: FieldKind::Text, hint: ("默认 2097152", "Default 2097152") },
    FieldDef { id: "body_preview_bytes", group: FormGroup::Network, label: ("预览字节 (-body-preview)", "Body preview bytes"), kind: FieldKind::Text, hint: ("默认 4096", "Default 4096") },
    FieldDef { id: "sni", group: FormGroup::Network, label: ("TLS SNI [预留] (-sni)", "TLS SNI [reserved]"), kind: FieldKind::Text, hint: ("兼容预留，当前不生效", "Compatibility placeholder") },
    FieldDef { id: "auto_calibration", group: FormGroup::Network, label: ("自动校准 [预留] (-ac)", "Auto-cal [reserved]"), kind: FieldKind::Bool, hint: ("预留，当前不生效", "Reserved placeholder") },
    FieldDef { id: "auto_calibration_scope", group: FormGroup::Network, label: ("校准作用域 [预留]", "AC scope [reserved]"), kind: FieldKind::Choice(&["job", "host", "global"]), hint: ("预留，当前不生效", "Reserved placeholder") },
    FieldDef { id: "auto_calibration_ignore", group: FormGroup::Network, label: ("校准忽略键 [预留]", "AC ignore [reserved]"), kind: FieldKind::List, hint: ("预留，当前不生效", "Reserved placeholder") },
];

/// CLI flags that map to TUI actions rather than persistent form fields.
pub const ACTION_ONLY_CLI_ARGS: &[&str] = &["dry_run", "explain", "request_dry_run"];

#[derive(Clone, Debug)]
pub struct TaskForm {
    pub url: String,
    pub request: String,
    pub request_proto: String,
    pub method: String,
    pub headers: Vec<String>,
    pub data: String,
    pub cookies: Vec<String>,
    pub wordlists: Vec<String>,
    pub inline_words: String,
    pub mode: String,
    pub order: String,
    pub extensions: String,
    pub ignore_wordlist_comments: bool,
    pub encoders: Vec<String>,
    pub budget_requests: String,
    pub match_status: String,
    pub filter_status: String,
    pub match_size: String,
    pub filter_size: String,
    pub match_words: String,
    pub filter_words: String,
    pub match_lines: String,
    pub filter_lines: String,
    pub match_regex: Vec<String>,
    pub filter_regex: Vec<String>,
    pub match_header_regex: Vec<String>,
    pub filter_header_regex: Vec<String>,
    pub match_time: String,
    pub filter_time: String,
    pub matcher_mode: String,
    pub filter_mode: String,
    pub concurrency: String,
    pub rate: String,
    pub timeout_secs: String,
    pub delay: String,
    pub schedule: String,
    pub target_key: String,
    pub target_window: String,
    pub target_burst: String,
    pub precheck: String,
    pub precheck_key: String,
    pub precheck_report_only: bool,
    pub precheck_attempts: String,
    pub precheck_timeout_secs: String,
    pub stop_scope: Vec<String>,
    pub stop_on_match: String,
    pub output: String,
    pub output_format: String,
    pub silent: bool,
    pub output_directory: String,
    pub error_log: String,
    pub summary_json: String,
    pub no_progress: bool,
    pub proxy: String,
    pub replay_proxy: String,
    pub follow_redirects: bool,
    pub raw_uri: bool,
    pub http2: bool,
    pub ssl_verify: String,
    pub keepalive: String,
    pub dns_cache: String,
    pub dns_cache_ttl_secs: String,
    pub dns_negative_cache_ttl_secs: String,
    pub dns_max_concurrent: String,
    pub client_cert: String,
    pub client_key: String,
    pub ignore_body: bool,
    pub max_body_bytes: String,
    pub body_preview_bytes: String,
    pub sni: String,
    pub auto_calibration: bool,
    pub auto_calibration_scope: String,
    pub auto_calibration_ignore: Vec<String>,
}

impl Default for TaskForm {
    fn default() -> Self {
        Self {
            url: String::new(),
            request: String::new(),
            request_proto: "https".into(),
            method: "GET".into(),
            headers: Vec::new(),
            data: String::new(),
            cookies: Vec::new(),
            wordlists: Vec::new(),
            inline_words: String::new(),
            mode: "clusterbomb".into(),
            order: String::new(),
            extensions: String::new(),
            ignore_wordlist_comments: false,
            encoders: Vec::new(),
            budget_requests: String::new(),
            match_status: String::new(),
            filter_status: String::new(),
            match_size: String::new(),
            filter_size: String::new(),
            match_words: String::new(),
            filter_words: String::new(),
            match_lines: String::new(),
            filter_lines: String::new(),
            match_regex: Vec::new(),
            filter_regex: Vec::new(),
            match_header_regex: Vec::new(),
            filter_header_regex: Vec::new(),
            match_time: String::new(),
            filter_time: String::new(),
            matcher_mode: "or".into(),
            filter_mode: "or".into(),
            concurrency: "20".into(),
            rate: "0".into(),
            timeout_secs: "10".into(),
            delay: String::new(),
            schedule: "default".into(),
            target_key: String::new(),
            target_window: "100".into(),
            target_burst: "3".into(),
            precheck: "on".into(),
            precheck_key: String::new(),
            precheck_report_only: false,
            precheck_attempts: "3".into(),
            precheck_timeout_secs: "3".into(),
            stop_scope: Vec::new(),
            stop_on_match: String::new(),
            output: String::new(),
            output_format: "console".into(),
            silent: false,
            output_directory: String::new(),
            error_log: String::new(),
            summary_json: String::new(),
            no_progress: false,
            proxy: String::new(),
            replay_proxy: String::new(),
            follow_redirects: false,
            raw_uri: false,
            http2: false,
            ssl_verify: "off".into(),
            keepalive: "on".into(),
            dns_cache: "on".into(),
            dns_cache_ttl_secs: "300".into(),
            dns_negative_cache_ttl_secs: "30".into(),
            dns_max_concurrent: "64".into(),
            client_cert: String::new(),
            client_key: String::new(),
            ignore_body: false,
            max_body_bytes: DEFAULT_MAX_BODY_BYTES.to_string(),
            body_preview_bytes: DEFAULT_BODY_PREVIEW_BYTES.to_string(),
            sni: String::new(),
            auto_calibration: false,
            auto_calibration_scope: "job".into(),
            auto_calibration_ignore: Vec::new(),
        }
    }
}

impl TaskForm {
    pub fn fields_in(group: FormGroup) -> Vec<&'static FieldDef> {
        FORM_FIELDS.iter().filter(|f| f.group == group).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.url.trim().is_empty() && self.request.trim().is_empty()
    }

    pub fn template_dir_scan() -> Self {
        Self {
            url: "https://example.com/FUZZ".into(),
            inline_words: "admin,login,api,robots.txt,backup".into(),
            filter_status: "404".into(),
            ..Self::default()
        }
    }

    pub fn template_param_fuzz() -> Self {
        Self {
            url: "https://example.com/?FUZZ=1".into(),
            inline_words: "id,page,debug,test,redirect".into(),
            filter_status: "404".into(),
            ..Self::default()
        }
    }

    pub fn from_cli(cli: &Cli) -> Self {
        Self {
            url: cli.url.clone().unwrap_or_default(),
            request: cli.request.clone().unwrap_or_default(),
            request_proto: cli.request_proto.clone(),
            method: cli.method.clone(),
            headers: cli.headers.clone(),
            data: cli.data.clone().unwrap_or_default(),
            cookies: cli.cookies.clone(),
            wordlists: cli.wordlists.clone(),
            inline_words: String::new(),
            mode: cli.mode.to_string(),
            order: cli.order.clone().unwrap_or_default(),
            extensions: cli.extensions.clone().unwrap_or_default(),
            ignore_wordlist_comments: cli.ignore_wordlist_comments,
            encoders: cli.encoders.clone(),
            budget_requests: cli.budget_requests.map(|v| v.to_string()).unwrap_or_default(),
            match_status: cli.match_status.clone().unwrap_or_default(),
            filter_status: cli.filter_status.clone().unwrap_or_default(),
            match_size: cli.match_size.clone().unwrap_or_default(),
            filter_size: cli.filter_size.clone().unwrap_or_default(),
            match_words: cli.match_words.clone().unwrap_or_default(),
            filter_words: cli.filter_words.clone().unwrap_or_default(),
            match_lines: cli.match_lines.clone().unwrap_or_default(),
            filter_lines: cli.filter_lines.clone().unwrap_or_default(),
            match_regex: cli.match_regex.clone(),
            filter_regex: cli.filter_regex.clone(),
            match_header_regex: cli.match_header_regex.clone(),
            filter_header_regex: cli.filter_header_regex.clone(),
            match_time: cli.match_time.clone().unwrap_or_default(),
            filter_time: cli.filter_time.clone().unwrap_or_default(),
            matcher_mode: cli.matcher_mode.to_string(),
            filter_mode: cli.filter_mode.to_string(),
            concurrency: cli.concurrency.to_string(),
            rate: cli.rate.to_string(),
            timeout_secs: cli.timeout_secs.to_string(),
            delay: cli.delay.clone().unwrap_or_default(),
            schedule: cli.schedule.to_string(),
            target_key: cli.target_key.clone().unwrap_or_default(),
            target_window: cli.target_window.to_string(),
            target_burst: cli.target_burst.to_string(),
            precheck: cli.precheck.clone(),
            precheck_key: cli.precheck_key.clone().unwrap_or_default(),
            precheck_report_only: cli.precheck_report_only,
            precheck_attempts: cli.precheck_attempts.to_string(),
            precheck_timeout_secs: cli.precheck_timeout_secs.to_string(),
            stop_scope: cli.stop_scope.clone(),
            stop_on_match: cli.stop_on_match.map(|v| v.to_string()).unwrap_or_default(),
            output: cli.output.clone().unwrap_or_default(),
            output_format: cli.output_format.to_string(),
            silent: cli.silent,
            output_directory: cli.output_directory.clone().unwrap_or_default(),
            error_log: cli.error_log.clone().unwrap_or_default(),
            summary_json: cli.summary_json.clone().unwrap_or_default(),
            no_progress: cli.no_progress,
            proxy: cli.proxy.clone().unwrap_or_default(),
            replay_proxy: cli.replay_proxy.clone().unwrap_or_default(),
            follow_redirects: cli.follow_redirects,
            raw_uri: cli.raw_uri,
            http2: cli.http2,
            ssl_verify: cli.ssl_verify.clone(),
            keepalive: cli.keepalive.clone(),
            dns_cache: cli.dns_cache.clone(),
            dns_cache_ttl_secs: cli.dns_cache_ttl_secs.to_string(),
            dns_negative_cache_ttl_secs: cli.dns_negative_cache_ttl_secs.to_string(),
            dns_max_concurrent: cli.dns_max_concurrent.to_string(),
            client_cert: cli.client_cert.clone().unwrap_or_default(),
            client_key: cli.client_key.clone().unwrap_or_default(),
            ignore_body: cli.ignore_body,
            max_body_bytes: cli.max_body_bytes.to_string(),
            body_preview_bytes: cli.body_preview_bytes.to_string(),
            sni: cli.sni.clone().unwrap_or_default(),
            auto_calibration: cli.auto_calibration,
            auto_calibration_scope: cli.auto_calibration_scope.clone(),
            auto_calibration_ignore: cli.auto_calibration_ignore.clone(),
        }
    }

    pub fn from_argv(args: &[String]) -> Result<(Self, bool)> {
        let mut argv = vec!["rfuzz".to_string()];
        let slice = if args.first().is_some_and(|s| {
            let low = s.to_ascii_lowercase();
            low == "rfuzz" || low.ends_with("/rfuzz") || low.ends_with("\\rfuzz.exe")
        }) {
            &args[1..]
        } else {
            args
        };
        argv.extend(slice.iter().cloned());
        let normalized = normalize_ffuf_style_args(argv);
        let cli = Cli::try_parse_from(normalized).map_err(|e| anyhow!("{e}"))?;
        let wants_dry_run = cli.dry_run || cli.explain || cli.request_dry_run;
        Ok((Self::from_cli(&cli), wants_dry_run))
    }

    pub fn from_command_line(line: &str) -> Result<(Self, bool)> {
        let tokens = split_shell_command(line)?;
        Self::from_argv(&tokens)
    }

    pub fn to_argv(&self) -> Vec<String> {
        let mut out = vec!["rfuzz".to_string()];
        let push_opt = |out: &mut Vec<String>, flag: &str, val: &str| {
            let v = val.trim();
            if !v.is_empty() {
                out.push(flag.to_string());
                out.push(v.to_string());
            }
        };
        let push_non_def = |out: &mut Vec<String>, flag: &str, val: &str, def: &str| {
            let v = val.trim();
            if !v.is_empty() && v != def {
                out.push(flag.to_string());
                out.push(v.to_string());
            }
        };

        push_opt(&mut out, "-u", &self.url);
        push_opt(&mut out, "--request", &self.request);
        if !self.request.trim().is_empty() {
            push_non_def(&mut out, "--request-proto", &self.request_proto, "https");
        }
        push_non_def(&mut out, "-X", &self.method, "GET");
        for h in &self.headers {
            push_opt(&mut out, "-H", h);
        }
        push_opt(&mut out, "-d", &self.data);
        for c in &self.cookies {
            push_opt(&mut out, "-b", c);
        }
        for w in &self.wordlists {
            push_opt(&mut out, "-w", w);
        }
        push_non_def(&mut out, "--mode", &self.mode, "clusterbomb");
        push_opt(&mut out, "--order", &self.order);
        push_opt(&mut out, "-e", &self.extensions);
        if self.ignore_wordlist_comments {
            out.push("--ic".into());
        }
        for e in &self.encoders {
            push_opt(&mut out, "--enc", e);
        }
        push_opt(&mut out, "--budget-requests", &self.budget_requests);
        push_opt(&mut out, "--mc", &self.match_status);
        push_opt(&mut out, "--fc", &self.filter_status);
        push_opt(&mut out, "--ms", &self.match_size);
        push_opt(&mut out, "--fs", &self.filter_size);
        push_opt(&mut out, "--mw", &self.match_words);
        push_opt(&mut out, "--fw", &self.filter_words);
        push_opt(&mut out, "--ml", &self.match_lines);
        push_opt(&mut out, "--fl", &self.filter_lines);
        for r in &self.match_regex {
            push_opt(&mut out, "--mr", r);
        }
        for r in &self.filter_regex {
            push_opt(&mut out, "--fr", r);
        }
        for r in &self.match_header_regex {
            push_opt(&mut out, "--mhr", r);
        }
        for r in &self.filter_header_regex {
            push_opt(&mut out, "--fhr", r);
        }
        push_opt(&mut out, "--mt", &self.match_time);
        push_opt(&mut out, "--ft", &self.filter_time);
        push_non_def(&mut out, "--mmode", &self.matcher_mode, "or");
        push_non_def(&mut out, "--fmode", &self.filter_mode, "or");
        push_non_def(&mut out, "-t", &self.concurrency, "20");
        push_non_def(&mut out, "--rate", &self.rate, "0");
        push_non_def(&mut out, "--timeout", &self.timeout_secs, "10");
        push_opt(&mut out, "-p", &self.delay);
        push_non_def(&mut out, "--schedule", &self.schedule, "default");
        push_opt(&mut out, "--target-key", &self.target_key);
        push_non_def(&mut out, "--target-window", &self.target_window, "100");
        push_non_def(&mut out, "--target-burst", &self.target_burst, "3");
        push_non_def(&mut out, "--precheck", &self.precheck, "on");
        push_opt(&mut out, "--precheck-key", &self.precheck_key);
        if self.precheck_report_only {
            out.push("--precheck-report-only".into());
        }
        push_non_def(&mut out, "--precheck-attempts", &self.precheck_attempts, "3");
        push_non_def(&mut out, "--precheck-timeout", &self.precheck_timeout_secs, "3");
        for s in &self.stop_scope {
            push_opt(&mut out, "--stop-scope", s);
        }
        push_opt(&mut out, "--stop-on-match", &self.stop_on_match);
        push_opt(&mut out, "-o", &self.output);
        push_non_def(&mut out, "--of", &self.output_format, "console");
        if self.silent {
            out.push("-s".into());
        }
        push_opt(&mut out, "--od", &self.output_directory);
        push_opt(&mut out, "--error-log", &self.error_log);
        push_opt(&mut out, "--summary-json", &self.summary_json);
        if self.no_progress {
            out.push("--no-progress".into());
        }
        push_opt(&mut out, "-x", &self.proxy);
        push_opt(&mut out, "--replay-proxy", &self.replay_proxy);
        if self.follow_redirects {
            out.push("-r".into());
        }
        if self.raw_uri {
            out.push("--raw".into());
        }
        if self.http2 {
            out.push("--http2".into());
        }
        push_non_def(&mut out, "--ssl-verify", &self.ssl_verify, "off");
        push_non_def(&mut out, "--keepalive", &self.keepalive, "on");
        push_non_def(&mut out, "--dns-cache", &self.dns_cache, "on");
        push_non_def(&mut out, "--dns-cache-ttl", &self.dns_cache_ttl_secs, "300");
        push_non_def(
            &mut out,
            "--dns-negative-cache-ttl",
            &self.dns_negative_cache_ttl_secs,
            "30",
        );
        push_non_def(&mut out, "--dns-max-concurrent", &self.dns_max_concurrent, "64");
        push_opt(&mut out, "--cc", &self.client_cert);
        push_opt(&mut out, "--ck", &self.client_key);
        if self.ignore_body {
            out.push("--ignore-body".into());
        }
        let def_max = DEFAULT_MAX_BODY_BYTES.to_string();
        let def_prev = DEFAULT_BODY_PREVIEW_BYTES.to_string();
        push_non_def(&mut out, "--max-body", &self.max_body_bytes, &def_max);
        push_non_def(&mut out, "--body-preview", &self.body_preview_bytes, &def_prev);
        push_opt(&mut out, "--sni", &self.sni);
        if self.auto_calibration {
            out.push("--ac".into());
        }
        push_non_def(&mut out, "--ac-scope", &self.auto_calibration_scope, "job");
        for ig in &self.auto_calibration_ignore {
            push_opt(&mut out, "--ac-ignore", ig);
        }
        out
    }

    pub fn command_line(&self) -> String {
        self.to_argv()
            .iter()
            .map(|a| quote_shell_arg(a))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn build_config(&self) -> Result<Config> {
        let mut argv = self.to_argv();
        let inline_vals: Vec<String> = self
            .inline_words
            .split([',', '\n'])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let has_inline = !inline_vals.is_empty();
        if has_inline && self.wordlists.is_empty() {
            argv.push("-w".into());
            argv.push("__inline__:FUZZ".into());
        }
        let normalized = normalize_ffuf_style_args(argv);
        let cli = Cli::try_parse_from(normalized).map_err(|e| anyhow!("{e}"))?;
        let mut config = Config::try_from(cli)?;
        if has_inline && self.wordlists.is_empty() {
            config.input.wordlists = vec![WordlistSpec {
                source: WordlistSource::Inline(Arc::new(inline_vals)),
                keyword: "FUZZ".to_string(),
            }];
        }
        Ok(config)
    }

    pub fn get_display(&self, id: &str) -> String {
        let b = |v: bool| if v { "on" } else { "off" }.to_string();
        match id {
            "url" => self.url.clone(),
            "request" => self.request.clone(),
            "request_proto" => self.request_proto.clone(),
            "method" => self.method.clone(),
            "headers" => self.headers.join("; "),
            "data" => self.data.clone(),
            "cookies" => self.cookies.join("; "),
            "wordlists" => self.wordlists.join(", "),
            "inline_words" => self.inline_words.clone(),
            "mode" => self.mode.clone(),
            "order" => self.order.clone(),
            "extensions" => self.extensions.clone(),
            "ignore_wordlist_comments" => b(self.ignore_wordlist_comments),
            "encoders" => self.encoders.join(", "),
            "budget_requests" => self.budget_requests.clone(),
            "match_status" => self.match_status.clone(),
            "filter_status" => self.filter_status.clone(),
            "match_size" => self.match_size.clone(),
            "filter_size" => self.filter_size.clone(),
            "match_words" => self.match_words.clone(),
            "filter_words" => self.filter_words.clone(),
            "match_lines" => self.match_lines.clone(),
            "filter_lines" => self.filter_lines.clone(),
            "match_regex" => self.match_regex.join(", "),
            "filter_regex" => self.filter_regex.join(", "),
            "match_header_regex" => self.match_header_regex.join(", "),
            "filter_header_regex" => self.filter_header_regex.join(", "),
            "match_time" => self.match_time.clone(),
            "filter_time" => self.filter_time.clone(),
            "matcher_mode" => self.matcher_mode.clone(),
            "filter_mode" => self.filter_mode.clone(),
            "concurrency" => self.concurrency.clone(),
            "rate" => self.rate.clone(),
            "timeout_secs" => self.timeout_secs.clone(),
            "delay" => self.delay.clone(),
            "schedule" => self.schedule.clone(),
            "target_key" => self.target_key.clone(),
            "target_window" => self.target_window.clone(),
            "target_burst" => self.target_burst.clone(),
            "precheck" => self.precheck.clone(),
            "precheck_key" => self.precheck_key.clone(),
            "precheck_report_only" => b(self.precheck_report_only),
            "precheck_attempts" => self.precheck_attempts.clone(),
            "precheck_timeout_secs" => self.precheck_timeout_secs.clone(),
            "stop_scope" => self.stop_scope.join(","),
            "stop_on_match" => self.stop_on_match.clone(),
            "output" => self.output.clone(),
            "output_format" => self.output_format.clone(),
            "silent" => b(self.silent),
            "output_directory" => self.output_directory.clone(),
            "error_log" => self.error_log.clone(),
            "summary_json" => self.summary_json.clone(),
            "no_progress" => b(self.no_progress),
            "proxy" => self.proxy.clone(),
            "replay_proxy" => self.replay_proxy.clone(),
            "follow_redirects" => b(self.follow_redirects),
            "raw_uri" => b(self.raw_uri),
            "http2" => b(self.http2),
            "ssl_verify" => self.ssl_verify.clone(),
            "keepalive" => self.keepalive.clone(),
            "dns_cache" => self.dns_cache.clone(),
            "dns_cache_ttl_secs" => self.dns_cache_ttl_secs.clone(),
            "dns_negative_cache_ttl_secs" => self.dns_negative_cache_ttl_secs.clone(),
            "dns_max_concurrent" => self.dns_max_concurrent.clone(),
            "client_cert" => self.client_cert.clone(),
            "client_key" => self.client_key.clone(),
            "ignore_body" => b(self.ignore_body),
            "max_body_bytes" => self.max_body_bytes.clone(),
            "body_preview_bytes" => self.body_preview_bytes.clone(),
            "sni" => self.sni.clone(),
            "auto_calibration" => b(self.auto_calibration),
            "auto_calibration_scope" => self.auto_calibration_scope.clone(),
            "auto_calibration_ignore" => self.auto_calibration_ignore.join(","),
            _ => String::new(),
        }
    }

    pub fn set_value(&mut self, id: &str, raw: String) {
        let split_semi = |s: &str| -> Vec<String> {
            s.split([';', '\n'])
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect()
        };
        let split_comma = |s: &str| -> Vec<String> {
            s.split([',', '\n'])
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect()
        };
        match id {
            "url" => self.url = raw,
            "request" => self.request = raw,
            "request_proto" => self.request_proto = raw,
            "method" => self.method = raw,
            "headers" => self.headers = split_semi(&raw),
            "data" => self.data = raw,
            "cookies" => self.cookies = split_semi(&raw),
            "wordlists" => self.wordlists = split_comma(&raw),
            "inline_words" => self.inline_words = raw,
            "mode" => self.mode = raw,
            "order" => self.order = raw,
            "extensions" => self.extensions = raw,
            "encoders" => self.encoders = split_comma(&raw),
            "budget_requests" => self.budget_requests = raw,
            "match_status" => self.match_status = raw,
            "filter_status" => self.filter_status = raw,
            "match_size" => self.match_size = raw,
            "filter_size" => self.filter_size = raw,
            "match_words" => self.match_words = raw,
            "filter_words" => self.filter_words = raw,
            "match_lines" => self.match_lines = raw,
            "filter_lines" => self.filter_lines = raw,
            "match_regex" => self.match_regex = split_comma(&raw),
            "filter_regex" => self.filter_regex = split_comma(&raw),
            "match_header_regex" => self.match_header_regex = split_comma(&raw),
            "filter_header_regex" => self.filter_header_regex = split_comma(&raw),
            "match_time" => self.match_time = raw,
            "filter_time" => self.filter_time = raw,
            "matcher_mode" => self.matcher_mode = raw,
            "filter_mode" => self.filter_mode = raw,
            "concurrency" => self.concurrency = raw,
            "rate" => self.rate = raw,
            "timeout_secs" => self.timeout_secs = raw,
            "delay" => self.delay = raw,
            "schedule" => self.schedule = raw,
            "target_key" => self.target_key = raw,
            "target_window" => self.target_window = raw,
            "target_burst" => self.target_burst = raw,
            "precheck" => self.precheck = raw,
            "precheck_key" => self.precheck_key = raw,
            "precheck_attempts" => self.precheck_attempts = raw,
            "precheck_timeout_secs" => self.precheck_timeout_secs = raw,
            "stop_scope" => self.stop_scope = split_comma(&raw),
            "stop_on_match" => self.stop_on_match = raw,
            "output" => self.output = raw,
            "output_format" => self.output_format = raw,
            "output_directory" => self.output_directory = raw,
            "error_log" => self.error_log = raw,
            "summary_json" => self.summary_json = raw,
            "proxy" => self.proxy = raw,
            "replay_proxy" => self.replay_proxy = raw,
            "ssl_verify" => self.ssl_verify = raw,
            "keepalive" => self.keepalive = raw,
            "dns_cache" => self.dns_cache = raw,
            "dns_cache_ttl_secs" => self.dns_cache_ttl_secs = raw,
            "dns_negative_cache_ttl_secs" => self.dns_negative_cache_ttl_secs = raw,
            "dns_max_concurrent" => self.dns_max_concurrent = raw,
            "client_cert" => self.client_cert = raw,
            "client_key" => self.client_key = raw,
            "max_body_bytes" => self.max_body_bytes = raw,
            "body_preview_bytes" => self.body_preview_bytes = raw,
            "sni" => self.sni = raw,
            "auto_calibration_scope" => self.auto_calibration_scope = raw,
            "auto_calibration_ignore" => self.auto_calibration_ignore = split_comma(&raw),
            _ => {}
        }
    }

    pub fn toggle_or_cycle(&mut self, field: &FieldDef) -> bool {
        match field.kind {
            FieldKind::Bool => {
                match field.id {
                    "ignore_wordlist_comments" => self.ignore_wordlist_comments = !self.ignore_wordlist_comments,
                    "precheck_report_only" => self.precheck_report_only = !self.precheck_report_only,
                    "silent" => self.silent = !self.silent,
                    "no_progress" => self.no_progress = !self.no_progress,
                    "follow_redirects" => self.follow_redirects = !self.follow_redirects,
                    "raw_uri" => self.raw_uri = !self.raw_uri,
                    "http2" => self.http2 = !self.http2,
                    "ignore_body" => self.ignore_body = !self.ignore_body,
                    "auto_calibration" => self.auto_calibration = !self.auto_calibration,
                    _ => return false,
                }
                true
            }
            FieldKind::Choice(opts) => {
                let cur = self.get_display(field.id);
                let pos = opts.iter().position(|o| *o == cur).unwrap_or(0);
                let next = opts[(pos + 1) % opts.len()].to_string();
                self.set_value(field.id, next);
                true
            }
            _ => false,
        }
    }
}

pub fn split_shell_command(input: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = input.chars().peekable();
    let mut has_token = false;

    while let Some(ch) = chars.next() {
        if in_single {
            if ch == '\'' {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                    cur.push('\'');
                } else {
                    in_single = false;
                }
            } else {
                cur.push(ch);
            }
        } else if in_double {
            if ch == '"' {
                in_double = false;
            } else if ch == '\\' {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            } else {
                cur.push(ch);
            }
        } else {
            match ch {
                '\'' => {
                    in_single = true;
                    has_token = true;
                }
                '"' => {
                    in_double = true;
                    has_token = true;
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                        has_token = true;
                    }
                }
                c if c.is_whitespace() => {
                    if has_token {
                        out.push(std::mem::take(&mut cur));
                        has_token = false;
                    }
                }
                other => {
                    cur.push(other);
                    has_token = true;
                }
            }
        }
    }
    if in_single || in_double {
        return Err(anyhow!("unclosed quote in command"));
    }
    if has_token {
        out.push(cur);
    }
    Ok(out)
}

pub fn quote_shell_arg(arg: &str) -> String {
    if !arg.is_empty()
        && arg.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '=' | ',' | '+')
        })
    {
        return arg.to_string();
    }
    #[cfg(windows)]
    {
        format!("'{}'", arg.replace('\'', "''"))
    }
    #[cfg(not(windows))]
    {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

#[allow(dead_code)]
fn _keep_enums_referenced(_: ModeArg, _: ScheduleArg, _: OutputFormatArg, _: SetModeArg) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cli_argument_is_mapped() {
        let cmd = Cli::command();
        for arg in cmd.get_arguments() {
            let id = arg.get_id().as_str();
            if matches!(id, "help" | "version") {
                continue;
            }
            let in_form = FORM_FIELDS.iter().any(|f| f.id == id);
            let in_actions = ACTION_ONLY_CLI_ARGS.contains(&id);
            assert!(
                in_form || in_actions,
                "CLI argument `{id}` is not mapped in TaskForm (FORM_FIELDS or ACTION_ONLY_CLI_ARGS)"
            );
        }
    }

    #[test]
    fn readme_examples_roundtrip_through_form() {
        let examples = [
            "rfuzz -w dirs.txt:DIR -u 'https://example.com/${{DIR}}$' -fc 404",
            "rfuzz -w passwords.txt:PASS -u https://example.com/login -X POST -H 'Content-Type: application/x-www-form-urlencoded' -d 'username=admin&password=${{PASS}}$' -fc 401",
            "rfuzz -request login.txt -request-proto https -w passwords.txt:PASS -fc 401",
            "rfuzz -u https://TARGET/login -w targets.txt:TARGET -w users.txt:USER -w passwords.txt:PASS -precheck-key TARGET -schedule rotate-window -target-key TARGET -target-window 100 -target-burst 3 -mhr 'Set-Cookie: session_id=' -o result.jsonl -of jsonl -t 100",
            "rfuzz -u https://TARGET/login -w targets.txt:TARGET -w users.txt:USER -w passwords.txt:PASS -stop-scope TARGET,USER -stop-on-match 1",
        ];
        for line in examples {
            let (form, _) = TaskForm::from_command_line(line).unwrap();
            let orig_tokens = split_shell_command(line).unwrap();
            let orig_cli = Cli::try_parse_from(normalize_ffuf_style_args(orig_tokens)).unwrap();
            let rt_cli = Cli::try_parse_from(normalize_ffuf_style_args(form.to_argv())).unwrap();
            assert_eq!(format!("{orig_cli:?}"), format!("{rt_cli:?}"), "failed roundtrip for: {line}");
        }
    }
}
