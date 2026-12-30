//! Live run state, hit storage, error samples, and curl formatting for a single task.
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::engine::progress::{ErrorKind, ProgressReporter};
use crate::engine::run_api::{ErrorEvent, HitEvent, Plan, RunControl, RunPhase, RunSummary};
use crate::output::OutputRecord;

use super::filter::ResultFilter;
use super::form::quote_shell_arg;

pub const MAX_HITS_IN_UI: usize = 200_000;
pub const MAX_ERRORS_PER_KIND: usize = 200;
pub const GLOBAL_RAW_BUDGET_BYTES: usize = 256 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct HitItem {
    pub seq: u64,
    pub record: OutputRecord,
    pub raw_request: Option<String>,
    pub raw_response: Option<String>,
    pub raw_saved_path: Option<String>,
    pub replayed: bool,
    pub at: Duration,
    pub arrived: Instant,
    pub marked: bool,
}

impl HitItem {
    pub fn raw_len(&self) -> usize {
        self.raw_request.as_ref().map_or(0, String::len)
            + self.raw_response.as_ref().map_or(0, String::len)
    }

    pub fn release_raw(&mut self) -> usize {
        let freed = self.raw_len();
        self.raw_request = None;
        self.raw_response = None;
        freed
    }

    pub fn to_curl(&self) -> String {
        if let Some(raw) = &self.raw_request {
            let mut lines = raw.lines();
            let first = lines.next().unwrap_or("GET / HTTP/1.1");
            let method = first.split_whitespace().next().unwrap_or("GET");
            let mut parts = vec!["curl".to_string(), "-i".into(), "-s".into(), "-k".into()];
            if method != "GET" {
                parts.push("-X".into());
                parts.push(method.to_string());
            }
            let mut body_lines = Vec::new();
            let mut in_body = false;
            for line in lines {
                if !in_body {
                    if line.is_empty() {
                        in_body = true;
                        continue;
                    }
                    if let Some((k, _)) = line.split_once(':') {
                        if k.eq_ignore_ascii_case("host")
                            || k.eq_ignore_ascii_case("content-length")
                        {
                            continue;
                        }
                    }
                    parts.push("-H".into());
                    parts.push(quote_shell_arg(line));
                } else {
                    body_lines.push(line);
                }
            }
            let body = body_lines.join("\n");
            if !body.is_empty() {
                parts.push("--data-raw".into());
                parts.push(quote_shell_arg(&body));
            }
            parts.push(quote_shell_arg(&self.record.url));
            parts.join(" ")
        } else {
            format!("curl -i -s -k {}", quote_shell_arg(&self.record.url))
        }
    }
}

#[derive(Clone, Debug)]
pub struct ErrorSample {
    pub kind: ErrorKind,
    pub url: Option<String>,
    pub input: String,
    pub message: String,
    pub at: Duration,
}

#[derive(Clone, Debug)]
pub struct GroupedRow {
    pub status: u16,
    pub size: usize,
    pub words: usize,
    pub lines: usize,
    pub count: usize,
    pub first_hit_index: usize,
}

pub struct LiveRun {
    pub phase: RunPhase,
    pub control: RunControl,
    pub progress: ProgressReporter,
    pub config: Option<Config>,
    pub plan: Option<Plan>,
    pub precheck: Option<(usize, usize, usize, usize, usize)>,
    pub hits: Vec<HitItem>,
    pub hits_overflowed: bool,
    pub raw_bytes: usize,
    pub error_samples: [VecDeque<ErrorSample>; 8],
    pub filter_query: String,
    pub filter: ResultFilter,
    pub filter_err: Option<String>,
    pub grouped: bool,
    pub follow: bool,
    pub detail_tab: u8,
    pub detail_scroll: u16,
    pub detail_zoom: bool,
    pub warn_dismissed: bool,
    pub summary: Option<RunSummary>,
    pub exported: bool,
    pub read_only: bool,
}

impl LiveRun {
    pub fn new(config: Config, control: RunControl, progress: ProgressReporter) -> Self {
        Self {
            phase: RunPhase::LoadingWordlists,
            control,
            progress,
            config: Some(config),
            plan: None,
            precheck: None,
            hits: Vec::new(),
            hits_overflowed: false,
            raw_bytes: 0,
            error_samples: Default::default(),
            filter_query: String::new(),
            filter: ResultFilter::default(),
            filter_err: None,
            grouped: false,
            follow: true,
            detail_tab: 1, // Response by default
            detail_scroll: 0,
            detail_zoom: false,
            warn_dismissed: false,
            summary: None,
            exported: false,
            read_only: false,
        }
    }

    pub fn from_records(records: Vec<OutputRecord>) -> Self {
        let total = records.len();
        let progress = ProgressReporter::new(total, false);
        let now = Instant::now();
        let hits: Vec<HitItem> = records
            .into_iter()
            .enumerate()
            .map(|(i, record)| {
                let sig = crate::matcher::signature::ResponseSignature {
                    status: record.status,
                    size: record.size,
                    words: record.words,
                    lines: record.lines,
                    elapsed_ms: record.time_ms,
                    location: record.location.clone(),
                    title: record.title.clone(),
                    body_hash: record.body_hash,
                };
                progress.record_response_with_example(true, &sig, &record.input);
                HitItem {
                    seq: (i + 1) as u64,
                    record,
                    raw_request: None,
                    raw_response: None,
                    raw_saved_path: None,
                    replayed: false,
                    at: Duration::ZERO,
                    arrived: now,
                    marked: false,
                }
            })
            .collect();
        Self {
            phase: RunPhase::Finished,
            control: RunControl::inert(1, None),
            progress,
            config: None,
            plan: None,
            precheck: None,
            hits,
            hits_overflowed: false,
            raw_bytes: 0,
            error_samples: Default::default(),
            filter_query: String::new(),
            filter: ResultFilter::default(),
            filter_err: None,
            grouped: false,
            follow: false,
            detail_tab: 2, // Info tab for JSONL without raw
            detail_scroll: 0,
            detail_zoom: false,
            warn_dismissed: true,
            summary: None,
            exported: true,
            read_only: true,
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(
            self.phase,
            RunPhase::LoadingWordlists
                | RunPhase::Prechecking
                | RunPhase::Running
                | RunPhase::Stopping
        )
    }

    pub fn push_hit(&mut self, ev: HitEvent, now: Instant) {
        if self.hits.len() >= MAX_HITS_IN_UI {
            self.hits_overflowed = true;
            return;
        }
        let item = HitItem {
            seq: ev.seq,
            record: ev.record,
            raw_request: ev.raw_request,
            raw_response: ev.raw_response,
            raw_saved_path: ev.raw_saved_path,
            replayed: ev.replayed,
            at: ev.at,
            arrived: now,
            marked: false,
        };
        self.raw_bytes = self.raw_bytes.saturating_add(item.raw_len());
        self.hits.push(item);
    }

    pub fn push_error(&mut self, ev: ErrorEvent) {
        let idx = error_kind_index(ev.kind);
        let q = &mut self.error_samples[idx];
        if q.len() >= MAX_ERRORS_PER_KIND {
            q.pop_front();
        }
        let input = ev
            .input
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(",");
        q.push_back(ErrorSample {
            kind: ev.kind,
            url: ev.url,
            input,
            message: ev.message,
            at: ev.at,
        });
    }

    pub fn evict_raw(&mut self, bytes_needed: usize) -> usize {
        let mut freed = 0usize;
        for hit in &mut self.hits {
            if freed >= bytes_needed {
                break;
            }
            let f = hit.release_raw();
            if f > 0 {
                freed += f;
                self.raw_bytes = self.raw_bytes.saturating_sub(f);
            }
        }
        freed
    }

    pub fn apply_filter(&mut self, query: String) {
        self.filter_query = query.clone();
        let excluded = self.filter.excluded_sigs.clone();
        match ResultFilter::parse(&query) {
            Ok(mut f) => {
                f.excluded_sigs = excluded;
                self.filter = f;
                self.filter_err = None;
            }
            Err(e) => {
                self.filter_err = Some(e);
            }
        }
    }

    pub fn visible_indices(&self) -> Vec<usize> {
        self.hits
            .iter()
            .enumerate()
            .filter(|(_, h)| self.filter.matches(&h.record, h.marked))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn grouped_rows(&self) -> Vec<GroupedRow> {
        let mut groups: Vec<GroupedRow> = Vec::new();
        for (idx, h) in self.hits.iter().enumerate() {
            if !self.filter.matches(&h.record, h.marked) {
                continue;
            }
            if let Some(g) = groups.iter_mut().find(|g| {
                g.status == h.record.status
                    && g.size == h.record.size
                    && g.words == h.record.words
                    && g.lines == h.record.lines
            }) {
                g.count += 1;
            } else {
                groups.push(GroupedRow {
                    status: h.record.status,
                    size: h.record.size,
                    words: h.record.words,
                    lines: h.record.lines,
                    count: 1,
                    first_hit_index: idx,
                });
            }
        }
        groups.sort_by(|a, b| b.count.cmp(&a.count));
        groups
    }
}

pub fn error_kind_index(kind: ErrorKind) -> usize {
    match kind {
        ErrorKind::Timeout => 0,
        ErrorKind::Dns => 1,
        ErrorKind::Connect => 2,
        ErrorKind::Tls => 3,
        ErrorKind::Redirect => 4,
        ErrorKind::FileDescriptor => 5,
        ErrorKind::Request => 6,
        ErrorKind::Other => 7,
    }
}
