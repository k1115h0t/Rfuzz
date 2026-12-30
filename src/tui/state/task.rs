use super::super::{
    i18n::{self as m, Label, Lang},
    report::Summary,
};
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
    Sample(usize),
}

pub struct Log {
    pub elapsed: u64,
    pub label: Label,
    pub warning: bool,
}

pub struct Task {
    pub id: Id,
    pub name: String,
    pub source: Source,
    pub data: Option<Summary>,
    pub record: usize,
    pub playback: Option<super::playback::Playback>,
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
        match &self.source {
            Source::Blank => format!("{} {}", lang.t(m::UNTITLED), self.id),
            Source::File(path) => path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            Source::Sample(i) => format!("{} {}", lang.t(m::SAMPLE), ['A', 'B', 'C'][i % 3]),
        }
    }
    pub fn status(&self) -> Label {
        if let Some(p) = self.phase() {
            return p.label();
        }
        match (&self.source, &self.data) {
            (_, None) => m::DRAFT,
            (Source::File(_), _) => m::IMPORTED,
            _ => m::SAMPLE,
        }
    }
    pub fn log(&mut self, label: Label, warning: bool) {
        let cursor = &mut self.cursors[Tab::Logs as usize];
        let following = *cursor + 1 >= self.logs.len();
        if self.logs.len() == 5000 {
            self.logs.remove(0);
            *cursor = cursor.saturating_sub(1);
        }
        self.logs.push(Log {
            elapsed: self.created.elapsed().as_secs(),
            label,
            warning,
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
            Tab::Setup => SETUP_LEN,
            Tab::Results => self.data.is_some() as usize * 7,
            Tab::Errors => {
                self.data.as_ref().is_some_and(|s| s.error_counts.is_some()) as usize * 8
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
