use super::super::{
    action::{Action, Cmd},
    i18n::{self as m, Label, Lang},
    manager::Manager,
    picker::Picker,
    report::{check_path, ErrorCounts as ReportErrorCounts, Summary},
    runtime::{RuntimeMsg, SharedRuntime},
    ui::theme::{Mode, Theme},
};
use super::{
    dialog::{Dialog, Editor, ListKind},
    form::{FormGroup, TaskForm},
    run::LiveRun,
    task::{Id, Source, Tab},
};
use crate::config::Config;
use crate::engine::progress::ProgressReporter;
use crate::engine::run_api::{self, EngineEvent, LogLevel, RunControl, RunPhase};
use crate::output::OutputRecord;
use base64::Engine as _;
use std::{
    io::{IsTerminal, Write},
    path::PathBuf,
    time::{Duration, Instant},
};

pub struct App {
    pub lang: Lang,
    pub theme: Theme,
    pub ascii: bool,
    pub collapsed: bool,
    pub sidebar: bool,
    pub manager: Manager,
    pub rt: SharedRuntime,
    pub dialog: Option<Dialog>,
    pub picker: Option<Picker>,
    pub pending_baseline: Option<super::task::Id>,
    pub notice: Option<(String, Instant, bool)>,
    pub now: Instant,
    last_frame: Instant,
    pub dir: PathBuf,
    pub last_interrupt: Option<Instant>,
    pub last_click: Option<(Instant, Action)>,
    pub quit: bool,
}
impl App {
    pub fn new(lang: Lang, mode: Mode, ascii: bool, dir: PathBuf) -> Self {
        let mut manager = Manager::default();
        manager.draft(lang, false);
        Self {
            lang,
            theme: Theme::detect(mode),
            ascii,
            collapsed: false,
            sidebar: false,
            manager,
            rt: SharedRuntime::new(),
            dialog: None,
            picker: None,
            pending_baseline: None,
            notice: None,
            now: Instant::now(),
            last_frame: Instant::now(),
            dir,
            last_interrupt: None,
            last_click: None,
            quit: false,
        }
    }
    pub fn t(&self, label: Label) -> &'static str {
        self.lang.t(label)
    }
    pub fn notify(&mut self, msg: impl Into<String>, error: bool) {
        self.notice = Some((msg.into(), self.now + Duration::from_secs(3), error));
    }
    pub fn info(&mut self, l: Label) {
        self.notify(self.t(l), false)
    }
    pub fn fail(&mut self, l: Label) {
        self.notify(self.t(l), true)
    }
    pub fn tick(&mut self, now: Instant) -> bool {
        self.now = now;
        let expired = self.notice.as_ref().is_some_and(|(_, t, _)| now >= *t);
        if expired {
            self.notice = None;
        }
        let mut dirty = self.manager.expire(now) || expired;
        let msgs = self.rt.drain(20_000);
        if !msgs.is_empty() {
            dirty = true;
            for (id, msg) in msgs {
                self.handle_runtime_msg(id, msg);
            }
            self.manager.enforce_raw_budget();
            let started = self.manager.schedule_live(&self.rt);
            for sid in started {
                if let Some(i) = self.manager.index(sid) {
                    let name = self.manager.tasks[i].label(self.lang);
                    self.notify(format!("{name}: {}", self.t(m::RUNNING)), false);
                }
            }
        }
        let elapsed = now.saturating_duration_since(self.last_frame);
        if elapsed >= Duration::from_millis(66) {
            self.last_frame = now;
            dirty |= self.advance_demos(elapsed);
            if self.sync_live_snapshots() {
                dirty = true;
            }
        }
        dirty
    }

    fn sync_live_snapshots(&mut self) -> bool {
        let mut any_active = false;
        for task in &mut self.manager.tasks {
            let Some(live) = &task.live else { continue };
            if live.is_active() {
                any_active = true;
            }
            let snap = live.progress.snapshot();
            let filtered = snap
                .requests
                .saturating_sub(snap.matched.saturating_add(snap.errors));
            task.data = Some(Summary {
                total: snap.total as u64,
                completed: snap.completed as u64,
                requests: snap.requests as u64,
                matched: snap.matched as u64,
                filtered: filtered as u64,
                errors: snap.errors as u64,
                skipped: snap.skipped as u64,
                error_counts: Some(ReportErrorCounts {
                    timeout: snap.error_counts.timeout as u64,
                    dns: snap.error_counts.dns as u64,
                    connect: snap.error_counts.connect as u64,
                    tls: snap.error_counts.tls as u64,
                    redirect: snap.error_counts.redirect as u64,
                    file_descriptor: snap.error_counts.file_descriptor as u64,
                    request: snap.error_counts.request as u64,
                    other: snap.error_counts.other as u64,
                }),
            });
        }
        any_active
    }

    fn handle_runtime_msg(&mut self, id: Id, msg: RuntimeMsg) {
        let Some(idx) = self.manager.index(id) else {
            return;
        };
        let is_viewing = self.manager.active == Some(id)
            && self.manager.tasks[idx].tab == Tab::Results;
        match msg {
            RuntimeMsg::PlanReady(res) => {
                self.manager.tasks[idx].plan = Some(res);
            }
            RuntimeMsg::ReplayDone(res) => match res {
                Ok(out) => {
                    let summary = format!(
                        "Status {} | Size {} B | Words {} | Lines {} | {} ms",
                        out.status, out.size, out.words, out.lines, out.elapsed_ms
                    );
                    self.dialog = Some(Dialog::ReplayResult {
                        url: out.url,
                        summary,
                        raw: out.raw_response,
                    });
                    self.info(m::REPLAY_DONE);
                }
                Err(err) => self.notify(err, true),
            },
            RuntimeMsg::Engine(ev) => {
                let task = &mut self.manager.tasks[idx];
                match ev {
                    EngineEvent::Phase(phase) => {
                        let failed_msg = match &phase {
                            RunPhase::Failed(e) => Some(e.clone()),
                            _ => None,
                        };
                        if let Some(live) = task.live.as_mut() {
                            live.phase = phase;
                        }
                        if let Some(err) = failed_msg {
                            let name = task.label(self.lang);
                            task.log_text(LogLevel::Error, err.clone());
                            self.notify(format!("{name}: {err}"), true);
                        }
                    }
                    EngineEvent::Plan(plan) => {
                        task.log_text(
                            LogLevel::Info,
                            format!(
                                "plan: mode={} total={} concurrency={}",
                                plan.mode, plan.total, plan.concurrency
                            ),
                        );
                        if let Some(live) = task.live.as_mut() {
                            live.plan = Some(*plan);
                        }
                    }
                    EngineEvent::Log { level, message } => {
                        task.log_text(level, message);
                    }
                    EngineEvent::Precheck {
                        round,
                        rounds,
                        done,
                        total,
                        reachable,
                    } => {
                        if let Some(live) = task.live.as_mut() {
                            live.precheck = Some((round, rounds, done, total, reachable));
                        }
                    }
                    EngineEvent::Hit(hit) => {
                        let first_hit = task.live.as_ref().is_some_and(|l| l.hits.is_empty());
                        if let Some(live) = task.live.as_mut() {
                            live.push_hit(*hit, self.now);
                            if live.follow && !live.grouped {
                                let len = live.visible_indices().len();
                                if len > 0 {
                                    task.cursors[Tab::Results as usize] = len - 1;
                                }
                            }
                        }
                        if !is_viewing {
                            task.unread += 1;
                            if first_hit {
                                let name = task.label(self.lang);
                                self.notify(
                                    format!("{name}: {}", self.t(m::MATCHED)),
                                    false,
                                );
                            }
                        }
                    }
                    EngineEvent::Error(err) => {
                        if let Some(live) = task.live.as_mut() {
                            live.push_error(*err);
                        }
                    }
                    EngineEvent::Finished(summary) => {
                        let name = task.label(self.lang);
                        let matched = summary.matched;
                        if let Some(live) = task.live.as_mut() {
                            live.phase = RunPhase::Finished;
                            live.summary = Some(*summary);
                        }
                        if !is_viewing {
                            self.notify(
                                format!("{name}: {} ({matched})", self.t(m::DONE)),
                                false,
                            );
                        }
                    }
                }
            }
        }
    }

    pub fn seed_from_cli_args(&mut self, args: &[String], autostart: bool) {
        match TaskForm::from_argv(args) {
            Ok((form, wants_dry_run)) => {
                if !self.manager.available_draft() {
                    let t = self.manager.fresh();
                    self.manager.append(t);
                }
                if let Some(t) = self.manager.task_mut() {
                    t.form = form;
                    t.source = Source::Live;
                    t.dirty = true;
                    t.tab = Tab::Setup;
                }
                self.trigger_plan_preview();
                if wants_dry_run {
                    self.run_dry_run();
                } else if autostart {
                    self.request_launch();
                }
            }
            Err(e) => self.notify(format!("{e}"), true),
        }
    }

    pub fn trigger_plan_preview(&mut self) {
        let Some(t) = self.manager.task_mut() else {
            return;
        };
        if t.form.is_empty() {
            t.plan = None;
            return;
        }
        match t.form.build_config() {
            Ok(cfg) => {
                let id = t.id;
                self.rt.spawn_plan(id, cfg);
            }
            Err(e) => {
                t.plan = Some(Err(format!("{e:#}")));
            }
        }
    }

    pub fn apply_field_edit(&mut self, field_id: &str, value: String) {
        if let Some(t) = self.manager.task_mut() {
            if t.is_frozen() {
                self.fail(m::FROZEN_NOTE);
                return;
            }
            t.form.set_value(field_id, value);
            t.source = Source::Live;
            t.dirty = true;
        }
        self.trigger_plan_preview();
    }

    pub fn import_command_line(&mut self, line: &str) {
        match TaskForm::from_command_line(line) {
            Ok((form, wants_dry)) => {
                if self.manager.task().is_some_and(|t| t.is_frozen()) {
                    let t = self.manager.fresh();
                    self.manager.append(t);
                }
                if let Some(t) = self.manager.task_mut() {
                    t.form = form;
                    t.source = Source::Live;
                    t.dirty = true;
                    t.tab = Tab::Setup;
                }
                self.trigger_plan_preview();
                if wants_dry {
                    self.run_dry_run();
                } else {
                    self.info(m::IMPORT_OK);
                }
            }
            Err(e) => self.notify(format!("{e}"), true),
        }
    }

    pub fn run_dry_run(&mut self) {
        let Some(t) = self.manager.task_mut() else {
            return;
        };
        match t.form.build_config().and_then(|c| run_api::build_plan(&c)) {
            Ok(plan) => {
                t.log_text(
                    LogLevel::Info,
                    format!(
                        "dry-run: mode={} schedule={} total={} concurrency={} timeout={}s",
                        plan.mode, plan.schedule, plan.total, plan.concurrency, plan.timeout_secs
                    ),
                );
                if let Some(req) = &plan.first_request {
                    for line in req.lines().take(8) {
                        t.log_text(LogLevel::Info, format!("  {line}"));
                    }
                }
                for w in &plan.warnings {
                    t.log_text(LogLevel::Warn, w.clone());
                }
                t.plan = Some(Ok(plan));
                t.tab = Tab::Logs;
                self.info(m::PLAN_DONE);
            }
            Err(e) => self.notify(format!("{e:#}"), true),
        }
    }

    pub fn request_launch(&mut self) {
        let Some(t) = self.manager.task() else {
            return;
        };
        if t.is_frozen() {
            self.fail(m::FROZEN_NOTE);
            return;
        }
        let id = t.id;
        let mut config = match t.form.build_config() {
            Ok(c) => c,
            Err(e) => {
                self.notify(format!("{e:#}"), true);
                return;
            }
        };
        if let Some(conflict) = self.manager.output_conflict(id, &config) {
            self.notify(format!("{}: {conflict}", self.t(m::CONFLICT_OUT)), true);
            return;
        }
        let mut warnings = Vec::new();
        if let Some(fd_plan) = crate::runtime_limits::estimate_fd_plan(&config) {
            config.execution.concurrency = fd_plan.effective_concurrency;
            let (is_warn, msg) = crate::runtime_limits::format_fd_limit_hint(fd_plan);
            if is_warn {
                warnings.push(msg);
            }
        }
        let plan = match run_api::build_plan(&config) {
            Ok(p) => p,
            Err(e) => {
                self.notify(format!("{e:#}"), true);
                return;
            }
        };
        if let Some(other) = self.manager.same_host_warning(id, &plan) {
            warnings.push(format!("Same target host as active task: {other}"));
        }
        if config.output.path.is_none() {
            warnings.push(self.t(m::UNSAVED_HITS).to_string());
        }
        let queued = self.manager.active_live_count() >= self.manager.limit;
        self.dialog = Some(Dialog::LaunchConfirm {
            id,
            plan: Box::new(plan),
            config: Box::new(config),
            warning: (!warnings.is_empty()).then(|| warnings.join(" | ")),
            queued,
            choice: 1,
        });
    }

    pub fn confirm_launch(&mut self, id: Id, config: Config) {
        let Some(idx) = self.manager.index(id) else {
            return;
        };
        if let Some(fd_plan) = crate::runtime_limits::estimate_fd_plan(&config) {
            let (is_warn, msg) = crate::runtime_limits::format_fd_limit_hint(fd_plan);
            self.manager.tasks[idx].log_text(
                if is_warn { LogLevel::Warn } else { LogLevel::Info },
                msg,
            );
        }
        self.manager.tasks[idx].queued_config = Some(config);
        self.manager.tasks[idx].source = Source::Live;
        self.manager.tasks[idx].tab = Tab::Results;
        self.manager.active = Some(id);
        self.sidebar = false;
        let started = self.manager.schedule_live(&self.rt);
        if started.contains(&id) {
            self.info(m::RUNNING);
        } else {
            self.info(m::WAITING);
        }
    }

    pub fn stop_selected_live(&mut self) {
        for id in self.manager.selection() {
            if let Some(i) = self.manager.index(id) {
                self.manager.tasks[i].queued_config = None;
                if let Some(live) = &self.manager.tasks[i].live {
                    live.control.request_stop();
                }
            }
        }
    }

    pub fn stop_all_live(&mut self) {
        for task in &mut self.manager.tasks {
            task.queued_config = None;
            if let Some(live) = &task.live {
                live.control.request_stop();
            }
        }
    }

    pub fn control_live_or_demo(&mut self, cmd: Cmd) {
        let is_live = self
            .manager
            .task()
            .is_some_and(|t| t.live.is_some() || t.queued_config.is_some());
        if !is_live && cmd != Cmd::PauseAll {
            self.control_demo(cmd);
            return;
        }
        match cmd {
            Cmd::Pause => {
                if let Some(live) = self.manager.task().and_then(|t| t.live.as_ref()) {
                    let next = !live.control.is_paused();
                    live.control.set_paused(next);
                    self.info(if next { m::PAUSED } else { m::RUNNING });
                }
            }
            Cmd::PauseAll => {
                let any_live = self
                    .manager
                    .tasks
                    .iter()
                    .any(|t| t.live.as_ref().is_some_and(LiveRun::is_active));
                if any_live {
                    let any_running = self.manager.tasks.iter().any(|t| {
                        t.live
                            .as_ref()
                            .is_some_and(|l| l.is_active() && !l.control.is_paused())
                    });
                    for t in &self.manager.tasks {
                        if let Some(live) = t.live.as_ref().filter(|l| l.is_active()) {
                            live.control.set_paused(any_running);
                        }
                    }
                    self.info(if any_running { m::PAUSED } else { m::RUNNING });
                }
                if self.manager.tasks.iter().any(|t| t.in_progress()) {
                    self.control_demo(Cmd::PauseAll);
                }
            }
            Cmd::Stop => {
                self.stop_selected_live();
                self.manager.schedule_live(&self.rt);
                if self.manager.task().is_some_and(|t| t.playback.is_some()) {
                    self.control_demo(Cmd::Stop);
                } else {
                    self.info(m::STOPPING);
                }
            }
            Cmd::Faster | Cmd::Slower => {
                const STEPS: [Option<u64>; 8] = [
                    Some(1),
                    Some(5),
                    Some(10),
                    Some(20),
                    Some(50),
                    Some(100),
                    Some(200),
                    None,
                ];
                if let Some(t) = self.manager.task_mut() {
                    if let Some(live) = &t.live {
                        let cur = live.control.rate();
                        let pos = STEPS
                            .iter()
                            .position(|s| *s == cur)
                            .unwrap_or(if cur.is_none() { STEPS.len() - 1 } else { 4 });
                        let next_pos = if cmd == Cmd::Faster {
                            (pos + 1).min(STEPS.len() - 1)
                        } else {
                            pos.saturating_sub(1)
                        };
                        let next_rate = STEPS[next_pos];
                        live.control.set_rate(next_rate);
                        let label = next_rate
                            .map(|r| format!("{r}/s"))
                            .unwrap_or_else(|| "unlimited".to_string());
                        t.log_text(LogLevel::Info, format!("rate adjusted -> {label}"));
                        self.notify(format!("Rate: {label}"), false);
                    }
                }
            }
            Cmd::Restart => {
                let form_clone = self.manager.task().map(|t| (t.label(self.lang), t.form.clone()));
                if let Some((old_name, form)) = form_clone {
                    let mut new = self.manager.fresh();
                    new.name = format!("{old_name} #{}", new.id);
                    new.form = form;
                    new.source = Source::Live;
                    new.dirty = true;
                    self.manager.append(new);
                    self.request_launch();
                }
            }
            _ => {}
        }
    }

    pub fn copy_osc52(&mut self, text: &str) {
        if std::io::stdout().is_terminal() {
            let b64 = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
            let _ = write!(std::io::stdout(), "\x1b]52;c;{b64}\x07");
            let _ = std::io::stdout().flush();
        }
        self.info(m::COPIED);
    }

    pub fn execute_replay(&mut self, hit_index: usize, via_proxy: bool) {
        let Some(t) = self.manager.task() else {
            return;
        };
        let Some(live) = &t.live else {
            return;
        };
        let Some(cfg) = live.config.clone() else {
            self.fail(m::NO_DATA);
            return;
        };
        let Some(hit) = live.hits.get(hit_index) else {
            return;
        };
        self.rt.spawn_replay(
            t.id,
            cfg,
            hit.record.input_values.clone(),
            hit.record.input.clone(),
            via_proxy,
        );
        self.info(m::LOADING);
    }

    fn try_open_jsonl_hits(&mut self, path: &PathBuf) -> bool {
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("jsonl"))
        {
            return false;
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            return false;
        };
        let mut records = Vec::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            #[derive(serde::Deserialize)]
            struct DiskRecord {
                url: String,
                status: u16,
                size: usize,
                words: usize,
                lines: usize,
                time_ms: u128,
                input: String,
                #[serde(default)]
                input_values: crate::template::render::InputMap,
                location: Option<String>,
                title: Option<String>,
                #[serde(default)]
                body_hash: u64,
            }
            let Ok(d) = serde_json::from_str::<DiskRecord>(trimmed) else {
                return false;
            };
            records.push(OutputRecord {
                url: d.url,
                status: d.status,
                size: d.size,
                words: d.words,
                lines: d.lines,
                time_ms: d.time_ms,
                input: d.input,
                input_values: d.input_values,
                location: d.location,
                title: d.title,
                body_hash: d.body_hash,
            });
        }
        if records.is_empty() {
            return false;
        }
        if !self.manager.available_draft() {
            let t = self.manager.fresh();
            self.manager.append(t);
        }
        let t = self.manager.task_mut().unwrap();
        t.source = Source::Jsonl(path.clone());
        t.live = Some(LiveRun::from_records(records));
        t.tab = Tab::Results;
        t.log(m::LOADED, false);
        self.sync_live_snapshots();
        self.picker = None;
        self.sidebar = false;
        self.info(m::LOADED);
        true
    }
    pub fn open(&mut self, path: PathBuf) -> bool {
        if let Err(e) = check_path(&path) {
            self.notify(e.message(self.lang), true);
            return false;
        }
        if let Some(id) = self.pending_baseline {
            if let Some(i) = self.manager.index(id) {
                if let Source::File(p) = &self.manager.tasks[i].source {
                    if p == &path
                        || p.canonicalize()
                            .is_ok_and(|orig| path.canonicalize().is_ok_and(|v| orig == v))
                    {
                        self.fail(m::DUPLICATE);
                        return false;
                    }
                }
            }
        }
        if self.pending_baseline.is_none() && self.try_open_jsonl_hits(&path) {
            return true;
        }
        match Summary::all(&path) {
            Err(e) => {
                self.notify(e.message(self.lang), true);
                false
            }
            Ok(data) => {
                if data.len() != 1 && self.pending_baseline.is_some() {
                    self.fail(m::ONE_BASE);
                    return false;
                }
                if let Some(parent) = path.parent() {
                    self.dir = parent.to_path_buf();
                }
                let count = data.len();
                let first = if self.manager.available_draft() {
                    self.manager.current()
                } else {
                    self.manager.tasks.len()
                };
                for (index, summary) in data.into_iter().enumerate() {
                    self.manager.load(Source::File(path.clone()), summary);
                    if count > 1 {
                        let task = self.manager.task_mut().unwrap();
                        task.record = index;
                        if task.name.is_empty() {
                            task.name = task.copied_name(self.lang, &format!("#{}", index + 1))
                        }
                    }
                }
                if count > 1 {
                    self.manager.row = first;
                    self.manager.active = None;
                }
                self.picker = None;
                self.sidebar = false;
                if let (Some(a), Some(b)) = (self.pending_baseline.take(), self.manager.active) {
                    self.show_comparison(a, b)
                } else {
                    self.info(m::LOADED);
                }
                true
            }
        }
    }
    pub fn reload(&mut self) {
        let Some(task) = self.manager.task_mut() else {
            return;
        };
        let Source::File(path) = &task.source else {
            return;
        };
        match Summary::all(path).and_then(|v| {
            v.into_iter()
                .nth(task.record)
                .ok_or(super::super::report::Issue::WrongFormat)
        }) {
            Err(e) => {
                task.log(m::CANNOT_READ, true);
                self.notify(e.message(self.lang), true)
            }
            Ok(data) => {
                task.log(m::RELOADED, false);
                task.data = Some(data);
                if task.tab == Tab::Setup {
                    task.tab = Tab::Results;
                }
                task.select(task.cursor());
                self.info(m::RELOADED)
            }
        }
    }
    pub fn jump(&mut self, slot: usize) {
        if slot > self.manager.tasks.len() {
            self.fail(m::NO_TASK);
            return;
        }
        self.manager.show(slot);
        self.sidebar = false;
    }
    pub fn tab(&mut self, tab: Tab) {
        if let Some(t) = self.manager.task_mut() {
            t.tab = tab;
            self.manager.active = Some(t.id);
            self.manager.mark_seen();
            self.sidebar = false;
        }
    }
    pub fn command(&mut self, c: Cmd) {
        use Cmd::*;
        if let Some(reason) = c.disabled(self) {
            self.fail(reason);
            return;
        }
        if let Some(tab) = c.tab() {
            self.tab(tab);
            return;
        }
        match c {
            New => self.list(ListKind::New),
            Blank | Clone => {
                self.manager.draft(self.lang, c == Clone);
                self.sidebar = false;
            }
            Open | Path => self.browse(c == Path),
            Demo => {
                self.manager.demo();
                self.sidebar = false;
            }
            Overview => self.jump(0),
            Previous | Next => {
                let len = self.manager.tasks.len();
                let current = if self.manager.active.is_none() {
                    0
                } else {
                    self.manager.current() + 1
                };
                let next = if c == Next {
                    (current + 1) % (len + 1)
                } else {
                    current.checked_sub(1).unwrap_or(len)
                };
                self.jump(next);
            }
            Up | Down => {
                self.manager.shift(if c == Up { -1 } else { 1 });
            }
            Focus => self.sidebar = !self.sidebar,
            Collapse => self.collapsed = !self.collapsed,
            Language => self.lang = self.lang.other(),
            Theme => {
                self.theme = self.theme.next();
                self.info(self.theme.mode.label());
            }
            Ascii => self.ascii = !self.ascii,
            Palette => self.list(ListKind::Palette),
            Help => self.list(ListKind::Help),
            Menu => self.list(ListKind::Task),
            Rename => {
                let name = self
                    .manager
                    .task()
                    .map(|t| t.label(self.lang))
                    .unwrap_or_default();
                self.dialog = Some(Dialog::Rename(Editor::new(name)));
            }
            SaveSession => self.save_session(),
            LoadSession => self.browse_session(),
            Export => self.start_export(),
            Compare => self.compare(),
            Mark => {
                if self.manager.active.is_some() {
                    if let Some(t) = self.manager.task_mut() {
                        let cursor = t.cursor();
                        if let Some(live) = t.live.as_mut() {
                            if let Some(&idx) = live.visible_indices().get(cursor) {
                                live.hits[idx].marked = !live.hits[idx].marked;
                            }
                        }
                    }
                } else {
                    self.manager.mark();
                }
            }
            SortNext | SortPrev => {
                use super::overview::Column;
                let len = Column::ALL.len();
                let index =
                    (self.manager.sort as usize + if c == SortNext { 1 } else { len - 1 }) % len;
                self.manager.sort_by(Column::ALL[index]);
                self.info(self.manager.sort.label())
            }
            Limit => self.dialog = Some(Dialog::Limit(Editor::new(self.manager.limit.to_string()))),
            Reload => {
                if let Some(t) = self.manager.task() {
                    if let Some(live) = &t.live {
                        if t.tab == Tab::Results && !live.read_only {
                            let vis = live.visible_indices();
                            if let Some(&hit_idx) = vis.get(t.cursor()) {
                                let url = live.hits[hit_idx].record.url.clone();
                                self.dialog = Some(Dialog::ReplayConfirm {
                                    hit_index: hit_idx,
                                    url,
                                    choice: 1,
                                });
                                return;
                            }
                        }
                    }
                }
                self.reload();
            }
            PlaySample => {
                let is_sample = self
                    .manager
                    .task()
                    .is_some_and(|t| matches!(t.source, Source::Sample(_)) && t.playback.is_none());
                if is_sample {
                    if let Some(task) = self.manager.task_mut() {
                        if let Source::Sample(index) = task.source {
                            task.play(index, false);
                            self.manager.active = Some(task.id);
                            self.sidebar = false;
                            self.manager.schedule();
                        }
                    }
                } else {
                    self.request_launch();
                }
            }
            DryRun => self.run_dry_run(),
            ImportCmd => {
                let cur = self
                    .manager
                    .task()
                    .map(|t| t.form.command_line())
                    .unwrap_or_default();
                self.dialog = Some(Dialog::ImportCmd(Editor::new(cur)));
            }
            CopyCmd => {
                if let Some(cmd_line) = self.manager.task().map(|t| t.form.command_line()) {
                    self.copy_osc52(&cmd_line);
                }
            }
            FilterHits => {
                let cur = self
                    .manager
                    .task()
                    .and_then(|t| t.live.as_ref())
                    .map(|l| l.filter_query.clone())
                    .unwrap_or_default();
                self.dialog = Some(Dialog::Filter(Editor::new(cur)));
            }
            GroupHits => {
                if let Some(live) = self.manager.task_mut().and_then(|t| t.live.as_mut()) {
                    live.grouped = !live.grouped;
                }
            }
            HideSimilar => {
                if let Some(t) = self.manager.task_mut() {
                    let cursor = t.cursor();
                    if let Some(live) = t.live.as_mut() {
                        let sig = if live.grouped {
                            live.grouped_rows()
                                .get(cursor)
                                .map(|g| (g.status, g.size, g.words, g.lines))
                        } else {
                            live.visible_indices().get(cursor).map(|&i| {
                                let r = &live.hits[i].record;
                                (r.status, r.size, r.words, r.lines)
                            })
                        };
                        if let Some(sig) = sig {
                            live.filter.hide_signature(sig);
                        }
                    }
                }
            }
            CopyCurl => {
                let curl = self.manager.task().and_then(|t| {
                    let live = t.live.as_ref()?;
                    let idx = *live.visible_indices().get(t.cursor())?;
                    Some(live.hits[idx].to_curl())
                });
                if let Some(c) = curl {
                    self.copy_osc52(&c);
                }
            }
            CopyUrl => {
                let url = self.manager.task().and_then(|t| {
                    let live = t.live.as_ref()?;
                    let idx = *live.visible_indices().get(t.cursor())?;
                    Some(live.hits[idx].record.url.clone())
                });
                if let Some(u) = url {
                    self.copy_osc52(&u);
                }
            }
            ZoomDetail => {
                if let Some(live) = self.manager.task_mut().and_then(|t| t.live.as_mut()) {
                    live.detail_zoom = !live.detail_zoom;
                }
            }
            TemplateDir | TemplateParam => {
                if !self.manager.available_draft() {
                    let t = self.manager.fresh();
                    self.manager.append(t);
                }
                if let Some(t) = self.manager.task_mut() {
                    t.form = if c == TemplateDir {
                        TaskForm::template_dir_scan()
                    } else {
                        TaskForm::template_param_fuzz()
                    };
                    t.source = Source::Live;
                    t.dirty = true;
                    t.tab = Tab::Setup;
                }
                self.sidebar = false;
                self.trigger_plan_preview();
            }
            Pause | PauseAll | Faster | Slower | Restart => self.control_live_or_demo(c),
            Stop => self.dialog = Some(Dialog::Confirm(Stop, 0)),
            Remove => self.dialog = Some(Dialog::Confirm(Remove, 0)),
            Quit => {
                if self
                    .manager
                    .tasks
                    .iter()
                    .any(|t| t.dirty || t.in_progress() || t.is_live_active())
                {
                    self.dialog = Some(Dialog::Confirm(Quit, 0))
                } else {
                    self.stop_all_live();
                    self.quit = true
                }
            }
            Undo => {
                self.manager.undo();
                self.info(m::RESTORED);
            }
            Move => self.move_by(1),
            Back => self.back(),
            Enter => self.enter(),
            Setup | Results | Errors | Logs => unreachable!(),
        }
    }
    pub fn enter(&mut self) {
        if self.sidebar {
            self.sidebar = false;
            return;
        }
        if self.manager.active.is_none() {
            if self.manager.tasks.is_empty() {
                self.list(ListKind::New)
            } else {
                self.jump(self.manager.row + 1)
            }
            return;
        }
        let Some(t) = self.manager.task() else { return };
        match t.tab {
            Tab::Setup => {
                if t.form.is_empty() && t.data.is_none() && t.playback.is_none() {
                    match &t.source {
                        Source::File(_) => {
                            self.reload();
                            return;
                        }
                        Source::Sample(_) => {
                            self.command(Cmd::PlaySample);
                            return;
                        }
                        _ => {}
                    }
                }
                if t.form_pane == 0 {
                    if let Some(t) = self.manager.task_mut() {
                        t.form_pane = 1;
                        t.form_field = 0;
                        t.cursors[Tab::Setup as usize] = 0;
                    }
                    return;
                }
                if t.is_frozen() {
                    self.fail(m::FROZEN_NOTE);
                    return;
                }
                let fields = TaskForm::fields_in(t.current_group());
                let idx = t.cursor().min(fields.len().saturating_sub(1));
                if let Some(field) = fields.get(idx) {
                    let fid = field.id;
                    let title = if self.lang == Lang::Zh {
                        field.label.0
                    } else {
                        field.label.1
                    }
                    .to_string();
                    let cur = t.form.get_display(fid);
                    if let Some(t_mut) = self.manager.task_mut() {
                        if t_mut.form.toggle_or_cycle(field) {
                            t_mut.source = Source::Live;
                            t_mut.dirty = true;
                            self.trigger_plan_preview();
                            return;
                        }
                    }
                    self.dialog = Some(Dialog::EditField {
                        field_id: fid,
                        title,
                        editor: Editor::new(cur),
                    });
                }
            }
            Tab::Results if t.live.is_some() => {
                if let Some(t_mut) = self.manager.task_mut() {
                    if let Some(live) = t_mut.live.as_mut() {
                        if live.grouped {
                            live.grouped = false;
                        } else {
                            live.detail_zoom = !live.detail_zoom;
                        }
                    }
                }
            }
            _ if t.len() == 0 => self.fail(m::NEED_DATA),
            _ => self.dialog = Some(Dialog::Detail),
        }
    }
    pub fn setup_actions(&self) -> [Cmd; super::task::SETUP_LEN] {
        use Cmd::*;
        let task = self.manager.task();
        let first = match task.map(|t| &t.source) {
            Some(Source::File(_)) if task.is_some_and(|t| t.data.is_some()) => {
                [Reload, Results, Compare, Export]
            }
            Some(Source::File(_)) => [Reload, Open, Path, Demo],
            Some(Source::Sample(_)) if task.is_some_and(|t| t.playback.is_some()) => {
                [Results, Restart, Compare, Export]
            }
            Some(Source::Sample(_)) => [PlaySample, Open, Path, Demo],
            _ => [Open, Path, Demo, LoadSession],
        };
        let last = if first.contains(&LoadSession) {
            Palette
        } else {
            LoadSession
        };
        let [a, b, c, d] = first;
        [a, b, c, d, Rename, Clone, SaveSession, last]
    }
    pub fn back(&mut self) {
        if self.dialog.take().is_some() {
            return;
        }
        if self.picker.take().is_some() {
            self.pending_baseline = None;
            return;
        }
        if self.manager.active.is_none() && !self.manager.marks.is_empty() {
            self.manager.marks.clear();
            return;
        }
        if self.sidebar {
            self.sidebar = false;
            return;
        }
        if self.manager.active.is_some()
            && self
                .manager
                .task()
                .is_some_and(|t| t.tab != Tab::Results && t.data.is_some())
        {
            self.tab(Tab::Results)
        } else {
            self.jump(0)
        }
    }
    pub fn move_by(&mut self, n: isize) {
        let change = |i: usize, len: usize| i.saturating_add_signed(n).min(len.saturating_sub(1));
        if self.sidebar {
            let current = if self.manager.active.is_some() {
                self.manager.current() + 1
            } else {
                0
            };
            self.manager
                .show(change(current, self.manager.tasks.len() + 1));
        } else if self.manager.active.is_none() {
            self.manager.move_overview(n, self.lang)
        } else if let Some(t) = self.manager.task_mut() {
            if t.tab == Tab::Setup && t.form_pane == 0 {
                let next = change(t.form_group, FormGroup::ALL.len());
                t.form_group = next;
                t.form_field = 0;
                t.cursors[Tab::Setup as usize] = 0;
            } else {
                let next = change(t.cursor(), t.len());
                if t.tab == Tab::Results {
                    if let Some(live) = t.live.as_mut() {
                        if n < 0 {
                            live.follow = false;
                        } else if next + 1 >= live.visible_indices().len() {
                            live.follow = true;
                        }
                    }
                }
                t.select(next);
            }
        }
    }
    pub fn dispatch(&mut self, action: Action) {
        self.notice = None;
        if self.dialog.is_some() {
            self.dialog_action(action);
            return;
        }
        if self.picker.is_some() {
            self.picker_action(action);
            return;
        }
        match action {
            Action::Run(c) => self.command(c),
            Action::Sort(field) => self.manager.sort_by(field),
            Action::MarkRow(n) => {
                self.manager.row = n;
                self.command(Cmd::Mark)
            }
            Action::Jump(n) => self.jump(n),
            Action::Move(n) => self.move_by(n),
            Action::Select(n) => {
                self.sidebar = false;
                if self.manager.active.is_none() {
                    self.manager.row = n.min(self.manager.tasks.len().saturating_sub(1));
                } else if let Some(t) = self.manager.task_mut() {
                    t.select(n);
                }
            }
            _ => {}
        }
    }
}
