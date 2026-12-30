//! Embedded engine API shared by the CLI and the interactive TUI.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use serde::Serialize;
use tokio::sync::{watch, Notify};

use crate::config::Config;
use crate::engine::progress::{ErrorCounts, ErrorKind, ProgressReporter, ResponseSignatureCount};
use crate::engine::rate_limiter::RateLimiter;
use crate::output::OutputRecord;
use crate::template::render::InputMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunPhase {
    LoadingWordlists,
    Prechecking,
    Running,
    Stopping,
    Finished,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone)]
pub struct PlanWordlist {
    pub keyword: String,
    pub count: usize,
    pub source: String,
}

#[derive(Debug, Clone)]
pub enum PlanHosts {
    Fixed(Vec<String>),
    Dynamic {
        keyword: String,
        count: usize,
        sample: Vec<String>,
    },
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub mode: &'static str,
    pub schedule: &'static str,
    pub total: usize,
    pub concurrency: usize,
    pub rate: Option<u64>,
    pub timeout_secs: u64,
    pub precheck: bool,
    pub output: Option<String>,
    pub summary_json: Option<String>,
    pub body_ignore: bool,
    pub body_max_bytes: usize,
    pub body_preview_bytes: usize,
    pub placeholders: Vec<String>,
    pub wordlists: Vec<PlanWordlist>,
    pub hosts: PlanHosts,
    pub first_request: Option<String>,
    pub raw_request_note: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct HitEvent {
    pub seq: u64,
    pub record: OutputRecord,
    pub raw_request: Option<String>,
    pub raw_response: Option<String>,
    pub raw_saved_path: Option<String>,
    pub replayed: bool,
    pub at: Duration,
}

#[derive(Debug, Clone)]
pub struct ErrorEvent {
    pub kind: ErrorKind,
    pub url: Option<String>,
    pub input: InputMap,
    pub message: String,
    pub at: Duration,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunSummary {
    pub total: usize,
    pub completed: usize,
    pub requests: usize,
    pub matched: usize,
    pub filtered: usize,
    pub errors: usize,
    pub skipped: usize,
    pub error_counts: ErrorCounts,
    pub top_signatures: Vec<ResponseSignatureCount>,
    pub output: Option<String>,
    pub raw_output_directory: Option<String>,
    pub error_log: Option<String>,
    pub stop_on_match_triggered: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stopped_by_user: bool,
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    Phase(RunPhase),
    Plan(Box<Plan>),
    Log {
        level: LogLevel,
        message: String,
    },
    Precheck {
        round: usize,
        rounds: usize,
        done: usize,
        total: usize,
        reachable: usize,
    },
    Hit(Box<HitEvent>),
    Error(Box<ErrorEvent>),
    Finished(Box<RunSummary>),
}

pub trait EventSink: Send + Sync {
    fn send(&self, event: EngineEvent);
}

#[derive(Clone)]
pub struct RunControl {
    paused_tx: watch::Sender<bool>,
    paused_rx: watch::Receiver<bool>,
    stop: Arc<AtomicBool>,
    stop_notify: Arc<Notify>,
    concurrency: Arc<AtomicUsize>,
    limiter: RateLimiter,
}

impl RunControl {
    pub fn new(concurrency: usize, rate_per_sec: Option<u64>) -> Self {
        let (paused_tx, paused_rx) = watch::channel(false);
        Self {
            paused_tx,
            paused_rx,
            stop: Arc::new(AtomicBool::new(false)),
            stop_notify: Arc::new(Notify::new()),
            concurrency: Arc::new(AtomicUsize::new(concurrency.max(1))),
            limiter: RateLimiter::new(rate_per_sec),
        }
    }

    pub fn inert(concurrency: usize, rate_per_sec: Option<u64>) -> Self {
        Self::new(concurrency, rate_per_sec)
    }

    pub fn set_paused(&self, paused: bool) {
        let _ = self.paused_tx.send(paused);
    }

    pub fn is_paused(&self) -> bool {
        *self.paused_rx.borrow()
    }

    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.paused_tx.send(false);
        self.stop_notify.notify_waiters();
    }

    pub fn stop_requested(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    pub fn set_concurrency(&self, value: usize) {
        self.concurrency.store(value.max(1), Ordering::Release);
    }

    pub fn concurrency(&self) -> usize {
        self.concurrency.load(Ordering::Acquire).max(1)
    }

    pub fn set_rate(&self, rate_per_sec: Option<u64>) {
        self.limiter.set_rate(rate_per_sec);
    }

    pub fn rate(&self) -> Option<u64> {
        self.limiter.rate()
    }

    pub fn limiter(&self) -> RateLimiter {
        self.limiter.clone()
    }

    pub async fn wait_if_paused(&self) {
        let mut rx = self.paused_rx.clone();
        while *rx.borrow() && !self.stop_requested() {
            tokio::select! {
                res = rx.changed() => {
                    if res.is_err() {
                        break;
                    }
                }
                _ = self.stop_notify.notified() => break,
            }
        }
    }
}

#[derive(Clone)]
pub struct RunHooks {
    pub sink: Arc<dyn EventSink>,
    pub control: RunControl,
    pub quiet: bool,
    pub progress: ProgressReporter,
    pub global_limiter: Option<RateLimiter>,
}

pub fn build_plan(config: &Config) -> Result<Plan> {
    crate::engine::scheduler::build_plan(config)
}

pub async fn run_with(config: Config, hooks: RunHooks) -> Result<RunSummary> {
    crate::engine::scheduler::run_with(config, hooks).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Cli;
    use crate::input::wordlist::{WordlistSource, WordlistSpec};
    use clap::Parser;
    use std::sync::Mutex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    struct VecSink(Arc<Mutex<Vec<EngineEvent>>>);
    impl EventSink for VecSink {
        fn send(&self, event: EngineEvent) {
            self.0.lock().unwrap().push(event);
        }
    }

    async fn spawn_local_server() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first = req.lines().next().unwrap_or("");
                    let (status, body) = if first.contains("/admin") || first.contains("/ok") {
                        ("200 OK", "found")
                    } else {
                        ("404 Not Found", "missing")
                    };
                    let resp = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                });
            }
        });
        format!("http://{addr}")
    }

    fn make_config(base: &str, words: &[&str], concurrency: usize) -> Config {
        let cli = Cli::try_parse_from([
            "rfuzz",
            "-u",
            &format!("{base}/FUZZ"),
            "-w",
            "dummy:FUZZ",
            "--fc",
            "404",
            "-t",
            &concurrency.to_string(),
            "--no-progress",
        ])
        .unwrap();
        let mut config = Config::try_from(cli).unwrap();
        config.input.wordlists = vec![WordlistSpec {
            source: WordlistSource::Inline(Arc::new(words.iter().map(|s| s.to_string()).collect())),
            keyword: "FUZZ".to_string(),
        }];
        config
    }

    #[tokio::test]
    async fn run_with_emits_hits_and_matches_summary() {
        let base = spawn_local_server().await;
        let config = make_config(&base, &["admin", "nope", "ok", "miss"], 2);
        let events = Arc::new(Mutex::new(Vec::new()));
        let hooks = RunHooks {
            sink: Arc::new(VecSink(Arc::clone(&events))),
            control: RunControl::new(2, None),
            quiet: true,
            progress: ProgressReporter::new(0, false),
            global_limiter: None,
        };
        let summary = run_with(config, hooks).await.unwrap();
        assert_eq!(summary.total, 4);
        assert_eq!(summary.completed, 4);
        assert_eq!(summary.matched, 2);
        assert_eq!(summary.filtered, 2);
        assert!(!summary.stopped_by_user);

        let recorded = events.lock().unwrap();
        let hits: Vec<_> = recorded
            .iter()
            .filter_map(|e| match e {
                EngineEvent::Hit(h) => Some(h),
                _ => None,
            })
            .collect();
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().all(|h| h.raw_request.is_some() && h.raw_response.is_some()));
    }

    #[tokio::test]
    async fn run_with_respects_pause_and_stop() {
        let base = spawn_local_server().await;
        let words: Vec<&str> = (0..40).map(|_| "ok").collect();
        let config = make_config(&base, &words, 1);
        let events = Arc::new(Mutex::new(Vec::new()));
        let control = RunControl::new(1, Some(20));
        control.set_paused(true);
        let progress = ProgressReporter::new(0, false);
        let hooks = RunHooks {
            sink: Arc::new(VecSink(Arc::clone(&events))),
            control: control.clone(),
            quiet: true,
            progress: progress.clone(),
            global_limiter: None,
        };
        let handle = tokio::spawn(async move { run_with(config, hooks).await });
        tokio::time::sleep(Duration::from_millis(80)).await;
        assert_eq!(progress.snapshot().completed, 0);
        control.request_stop();
        let summary = handle.await.unwrap().unwrap();
        assert!(summary.stopped_by_user);
        assert!(summary.completed < 40);
    }

    #[tokio::test]
    async fn parallel_runs_are_isolated() {
        let base = spawn_local_server().await;
        let global = RateLimiter::new(Some(200));
        let mut handles = Vec::new();
        for _ in 0..3 {
            let config = make_config(&base, &["admin", "nope", "ok"], 2);
            let events = Arc::new(Mutex::new(Vec::new()));
            let hooks = RunHooks {
                sink: Arc::new(VecSink(Arc::clone(&events))),
                control: RunControl::new(2, None),
                quiet: true,
                progress: ProgressReporter::new(0, false),
                global_limiter: Some(global.clone()),
            };
            handles.push(tokio::spawn(async move { run_with(config, hooks).await }));
        }
        for h in handles {
            let summary = h.await.unwrap().unwrap();
            assert_eq!(summary.total, 3);
            assert_eq!(summary.matched, 2);
        }
    }
}
