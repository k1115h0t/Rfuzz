use super::super::{
    i18n::{self as m, Label, Lang},
    report::Summary,
};
use super::{
    form::{FormGroup, TaskForm},
    run::LiveRun,
};
use crate::config::Config;
use crate::engine::run_api::{LogLevel, Plan, RunPhase};
use std::{path::PathBuf, time::Instant};

pub type Id = u64;
pub const SETUP_LEN: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Setup,
    Results,
    Errors,
    Logs,
}

impl Tab {
    pub const ALL: [Self; 4] = [Self::Setup, Self::Results, Self::Errors, Self::Logs];
    pub fn label(self) -> Label {
        [m::SETUP, m::RESULTS, m::ERRORS, m::LOGS][self as usize]
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Blank,
    File(PathBuf),
    Jsonl(PathBuf),
    Sample(usize),
    Live,
}

pub enum LogText {
    Static(Label),
    Dynamic(String),
}

pub struct Log {
    pub elapsed: u64,
    pub text: LogText,
    pub level: LogLevel,
}

impl Log {
    pub fn render(&self, lang: Lang) -> String {
        match &self.text {
            LogText::Static(l) => lang.t(*l).to_string(),
            LogText::Dynamic(s) => s.clone(),
        }
    }
    pub fn is_warn(&self) -> bool {
        self.level == LogLevel::Warn
    }
    pub fn is_err(&self) -> bool {
        self.level == LogLevel::Error
    }
}

pub struct Task {
    pub id: Id,
    pub name: String,
    pub source: Source,
    pub data: Option<Summary>,
    pub record: usize,
    pub playback: Option<super::playback::Playback>,
    pub form: TaskForm,
    pub form_group: usize,
    pub form_field: usize,
    pub form_pane: u8, // 0 = groups, 1 = fields
    pub plan: Option<Result<Plan, String>>,
    pub live: Option<LiveRun>,
    pub queued_config: Option<Config>,
    pub tab: Tab,
    pub cursors: [usize; 4],
    pub dirty: bool,
    pub unread: usize,
    pub logs: Vec<Log>,
    created: Instant,
}

impl Task {
    pub fn blank(id: Id) -> Self {
        let mut task = Self {
            id,
            name: String::new(),
            source: Source::Blank,
            data: None,
            record: 0,
            playback: None,
            form: TaskForm::default(),
            form_group: 0,
            form_field: 0,
            form_pane: 1,
            plan: None,
            live: None,
            queued_config: None,
            tab: Tab::Setup,
            cursors: [0; 4],
            dirty: false,
            unread: 0,
            logs: Vec::new(),
            created: Instant::now(),
        };
        task.log(m::CREATED, false);
        task
    }

    pub fn current_group(&self) -> FormGroup {
        FormGroup::ALL[self.form_group.min(FormGroup::ALL.len() - 1)]
    }

    pub fn is_frozen(&self) -> bool {
        self.live.is_some() || self.queued_config.is_some()
    }

    pub fn is_live_active(&self) -> bool {
        self.live.as_ref().is_some_and(LiveRun::is_active) || self.queued_config.is_some()
    }

    pub fn is_live_paused(&self) -> bool {
        self.live
            .as_ref()
            .is_some_and(|l| l.is_active() && l.control.is_paused())
    }

    pub fn copied_name(&self, lang: Lang, suffix: &str) -> String {
        let name = self.label(lang);
        let prefix: String = name
            .chars()
            .filter(|ch| !ch.is_control())
            .take(95usize.saturating_sub(suffix.chars().count()))
            .collect();
        format!("{prefix} {suffix}")
    }

    pub fn label(&self, lang: Lang) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        if !self.form.url.trim().is_empty() {
            if let Ok(parsed) = url::Url::parse(self.form.url.trim()) {
                if let Some(host) = parsed.host_str() {
                    let wl = self
                        .form
                        .wordlists
                        .first()
                        .and_then(|w| w.split(':').next())
                        .and_then(|p| std::path::Path::new(p).file_stem())
                        .map(|s| s.to_string_lossy().into_owned());
                    return match wl {
                        Some(w) if !w.is_empty() => format!("{host} · {w}"),
                        _ => host.to_string(),
                    };
                }
            }
        }
        match &self.source {
            Source::Blank | Source::Live => format!("{} {}", lang.t(m::UNTITLED), self.id),
            Source::File(path) | Source::Jsonl(path) => path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            Source::Sample(i) => format!("{} {}", lang.t(m::SAMPLE), ['A', 'B', 'C'][i % 3]),
        }
    }

    pub fn status(&self) -> Label {
        if self.queued_config.is_some() {
            return m::WAITING;
        }
        if let Some(live) = &self.live {
            if live.read_only {
                return m::IMPORTED;
            }
            if live.is_active() && live.control.is_paused() {
                return m::PAUSED;
            }
            return match &live.phase {
                RunPhase::LoadingWordlists => m::LOADING,
                RunPhase::Prechecking => m::PRECHECKING,
                RunPhase::Running => m::RUNNING,
                RunPhase::Stopping => m::STOPPING,
                RunPhase::Finished => {
                    if live.summary.as_ref().is_some_and(|s| s.stopped_by_user) {
                        m::STOPPED
                    } else {
                        m::DONE
                    }
                }
                RunPhase::Failed(_) => m::FAILED,
            };
        }
        if let Some(p) = self.phase() {
            return p.label();
        }
        match (&self.source, &self.data) {
            (_, None) => m::DRAFT,
            (Source::File(_) | Source::Jsonl(_), _) => m::IMPORTED,
            _ => m::SAMPLE,
        }
    }

    pub fn log(&mut self, label: Label, warning: bool) {
        self.push_log(
            LogText::Static(label),
            if warning {
                LogLevel::Warn
            } else {
                LogLevel::Info
            },
        );
    }

    pub fn log_text(&mut self, level: LogLevel, text: String) {
        self.push_log(LogText::Dynamic(text), level);
    }

    fn push_log(&mut self, text: LogText, level: LogLevel) {
        let cursor = &mut self.cursors[Tab::Logs as usize];
        let following = *cursor + 1 >= self.logs.len();
        if self.logs.len() == 5000 {
            self.logs.remove(0);
            *cursor = cursor.saturating_sub(1);
        }
        self.logs.push(Log {
            elapsed: self.created.elapsed().as_secs(),
            text,
            level,
        });
        if following {
            *cursor = self.logs.len() - 1;
        }
    }

    pub fn cursor(&self) -> usize {
        self.cursors[self.tab as usize]
    }

    pub fn len(&self) -> usize {
        match self.tab {
            Tab::Setup => {
                if self.form_pane == 0 {
                    FormGroup::ALL.len()
                } else {
                    TaskForm::fields_in(self.current_group()).len()
                }
            }
            Tab::Results => {
                if let Some(live) = &self.live {
                    if live.grouped {
                        live.grouped_rows().len()
                    } else {
                        live.visible_indices().len()
                    }
                } else {
                    self.data.is_some() as usize * 7
                }
            }
            Tab::Errors => {
                if self.live.is_some() {
                    8
                } else {
                    self.data.as_ref().is_some_and(|s| s.error_counts.is_some()) as usize * 8
                }
            }
            Tab::Logs => self.logs.len(),
        }
    }

    pub fn select(&mut self, n: usize) {
        self.cursors[self.tab as usize] = n.min(self.len().saturating_sub(1));
    }
}

pub const FIELDS: [Label; 15] = [
    m::TOTAL,
    m::DONE,
    m::REQUESTS,
    m::MATCHED,
    m::FILTERED,
    m::ERRORS,
    m::SKIPPED,
    m::TIMEOUT,
    m::DNS,
    m::CONNECT,
    m::TLS,
    m::REDIRECT,
    m::FD,
    m::REQUEST,
    m::OTHER,
];

impl Summary {
    pub fn number(&self, i: usize) -> Option<u64> {
        if i < 7 {
            return Some(
                [
                    self.total,
                    self.completed,
                    self.requests,
                    self.matched,
                    self.filtered,
                    self.errors,
                    self.skipped,
                ][i],
            );
        }
        let c = self.error_counts.as_ref()?;
        [
            c.timeout,
            c.dns,
            c.connect,
            c.tls,
            c.redirect,
            c.file_descriptor,
            c.request,
            c.other,
        ]
        .get(i - 7)
        .copied()
    }
    pub fn denominator(&self, i: usize) -> (Label, u64) {
        match i {
            3..=5 => (m::OF_REQUESTS, self.requests),
            7..=14 => (m::OF_ERRORS, self.errors),
            _ => (m::OF_TOTAL, self.total),
        }
    }
}
