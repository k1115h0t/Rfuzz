//! Single shared background tokio runtime for all concurrent TUI tasks, plans, and replays.
use std::sync::{mpsc, Arc};

use crate::config::Config;
use crate::engine::progress::ProgressReporter;
use crate::engine::rate_limiter::{DelayConfig, RateLimiter};
use crate::engine::run_api::{self, EngineEvent, EventSink, Plan, RunControl, RunHooks};
use crate::engine::worker;
use crate::http::client::build_client;
use crate::input::modes::InputCase;
use crate::matcher::legacy::ResponseNeed;
use crate::template::render::InputMap;

use super::state::task::Id;

#[derive(Debug, Clone)]
pub struct ReplayOutcome {
    pub url: String,
    pub status: u16,
    pub size: usize,
    pub words: usize,
    pub lines: usize,
    pub elapsed_ms: u128,
    pub raw_response: String,
}

pub enum RuntimeMsg {
    Engine(EngineEvent),
    PlanReady(Result<Plan, String>),
    ReplayDone(Result<ReplayOutcome, String>),
}

struct TaskSink {
    id: Id,
    tx: mpsc::Sender<(Id, RuntimeMsg)>,
}

impl EventSink for TaskSink {
    fn send(&self, event: EngineEvent) {
        let _ = self.tx.send((self.id, RuntimeMsg::Engine(event)));
    }
}

pub struct SharedRuntime {
    rt: Option<tokio::runtime::Runtime>,
    tx: mpsc::Sender<(Id, RuntimeMsg)>,
    rx: mpsc::Receiver<(Id, RuntimeMsg)>,
    pub global_limiter: RateLimiter,
}

impl SharedRuntime {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .ok();
        Self {
            rt,
            tx,
            rx,
            global_limiter: RateLimiter::new(None),
        }
    }

    pub fn spawn_run(
        &self,
        id: Id,
        config: Config,
        control: RunControl,
        progress: ProgressReporter,
    ) {
        let Some(rt) = &self.rt else {
            return;
        };
        let sink: Arc<dyn EventSink> = Arc::new(TaskSink {
            id,
            tx: self.tx.clone(),
        });
        let hooks = RunHooks {
            sink,
            control,
            quiet: true,
            progress,
            global_limiter: Some(self.global_limiter.clone()),
        };
        rt.spawn(async move {
            let _ = run_api::run_with(config, hooks).await;
        });
    }

    pub fn spawn_plan(&self, id: Id, config: Config) {
        let Some(rt) = &self.rt else {
            return;
        };
        let tx = self.tx.clone();
        rt.spawn_blocking(move || {
            let res = run_api::build_plan(&config).map_err(|e| format!("{e:#}"));
            let _ = tx.send((id, RuntimeMsg::PlanReady(res)));
        });
    }

    pub fn spawn_replay(
        &self,
        id: Id,
        config: Config,
        input_values: InputMap,
        display: String,
        via_replay_proxy: bool,
    ) {
        let Some(rt) = &self.rt else {
            return;
        };
        let tx = self.tx.clone();
        rt.spawn(async move {
            let mut req_cfg = config.request.clone();
            if via_replay_proxy {
                if let Some(rp) = req_cfg.replay_proxy.clone() {
                    req_cfg.proxy = Some(rp);
                }
            }
            let result = async {
                let client = build_client(&req_cfg)?;
                let case = InputCase {
                    values: input_values,
                    display,
                };
                let mut res = worker::execute_case(
                    client,
                    Arc::new(req_cfg),
                    RateLimiter::new(None),
                    DelayConfig::default(),
                    Arc::new(config.input.encoders.clone()),
                    ResponseNeed::BodyText,
                    case,
                )
                .await
                .map_err(|e| e.error)?;
                let raw_response = res.response.raw_response().to_string();
                let sig = res.response.signature;
                Ok::<ReplayOutcome, anyhow::Error>(ReplayOutcome {
                    url: res.url,
                    status: sig.status,
                    size: sig.size,
                    words: sig.words,
                    lines: sig.lines,
                    elapsed_ms: sig.elapsed_ms,
                    raw_response,
                })
            }
            .await
            .map_err(|e| format!("{e:#}"));
            let _ = tx.send((id, RuntimeMsg::ReplayDone(result)));
        });
    }

    pub fn drain(&self, limit: usize) -> Vec<(Id, RuntimeMsg)> {
        let mut batch = Vec::new();
        for _ in 0..limit {
            match self.rx.try_recv() {
                Ok(msg) => batch.push(msg),
                Err(_) => break,
            }
        }
        batch
    }
}
