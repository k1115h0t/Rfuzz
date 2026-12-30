//! Stable identities keep tabs and selections with the correct local document.
use super::{
    i18n::{self as m, Lang},
    report::Summary,
    runtime::SharedRuntime,
    state::{
        run::{LiveRun, GLOBAL_RAW_BUDGET_BYTES},
        task::{Id, Source, Tab, Task},
    },
};
use crate::config::Config;
use crate::engine::progress::ProgressReporter;
use crate::engine::run_api::{Plan, PlanHosts, RunControl};
use std::path::Path;
use std::time::{Duration, Instant};

use super::state::{overview::Column, playback::Phase};
struct Removal {
    slots: Vec<(usize, Task)>,
    until: Instant,
}
impl Default for Manager {
    fn default() -> Self {
        Self {
            tasks: vec![],
            active: None,
            row: 0,
            next: 0,
            removed: None,
            limit: 3,
            marks: vec![],
            sort: Column::Order,
            desc: false,
        }
    }
}
pub struct Manager {
    pub tasks: Vec<Task>,
    // None selects the overview, whose cursor is independent of the sidebar.
    pub active: Option<Id>,
    pub row: usize,
    next: Id,
    removed: Option<Removal>,
    pub limit: usize,
    pub marks: Vec<Id>,
    pub sort: Column,
    pub desc: bool,
}

impl Manager {
    pub fn index(&self, id: Id) -> Option<usize> {
        self.tasks.iter().position(|t| t.id == id)
    }
    pub fn current(&self) -> usize {
        self.active
            .and_then(|id| self.index(id))
            .unwrap_or(self.row)
    }
    pub fn task(&self) -> Option<&Task> {
        self.tasks.get(self.current())
    }
    pub fn task_mut(&mut self) -> Option<&mut Task> {
        let i = self.current();
        self.tasks.get_mut(i)
    }
    pub fn show(&mut self, slot: usize) {
        self.active = slot
            .checked_sub(1)
            .and_then(|i| self.tasks.get(i))
            .map(|t| t.id);
        if self.active.is_some() {
            self.row = slot - 1;
            self.mark_seen();
        }
    }
    pub fn fresh(&mut self) -> Task {
        self.next += 1;
        Task::blank(self.next)
    }
    pub fn append(&mut self, task: Task) {
        self.tasks.push(task);
        self.show(self.tasks.len());
    }
    pub fn empty_slot(&self) -> bool {
        self.available_draft() && self.task().is_some_and(|t| !t.dirty)
    }
    pub fn available_draft(&self) -> bool {
        self.active.is_some()
            && self.task().is_some_and(|t| {
                t.data.is_none()
                    && t.live.is_none()
                    && t.queued_config.is_none()
                    && t.source == Source::Blank
                    && t.form.is_empty()
            })
    }
    pub fn load(&mut self, source: Source, summary: Summary) {
        if !self.available_draft() {
            let task = self.fresh();
            self.append(task);
        }
        let t = self.task_mut().expect("created a slot");
        t.source = source;
        t.data = Some(summary);
        t.tab = Tab::Results;
        t.log(m::LOADED, false);
    }
    pub fn draft(&mut self, lang: Lang, clone: bool) {
        let mut new = self.fresh();
        if let Some(original) = self.task().filter(|_| clone) {
            new.name = original.copied_name(lang, lang.t(m::COPY));
            new.source = if original.source == Source::Live {
                Source::Live
            } else {
                original.source.clone()
            };
            new.form = original.form.clone();
            new.record = original.record;
            new.dirty = true;
            new.log(m::CLONED, false);
        }
        self.append(new)
    }
    pub fn demo(&mut self) {
        let first = if self.empty_slot() {
            self.current()
        } else {
            self.tasks.len()
        };
        let occupied = self
            .tasks
            .iter()
            .filter(|t| matches!(t.phase(), Some(Phase::Playing | Phase::Paused)))
            .count();
        for index in 0..3 {
            if !self.empty_slot() {
                let t = self.fresh();
                self.append(t);
            }
            let preview = occupied + index < self.limit;
            self.task_mut().unwrap().play(index, preview);
        }
        self.schedule();
        self.row = first;
        self.active = None;
    }
    pub fn shift(&mut self, step: isize) -> bool {
        let old = self.current();
        let new = old.saturating_add_signed(step);
        if old == new || new >= self.tasks.len() {
            return false;
        }
        self.tasks.swap(old, new);
        self.row = new;
        true
    }
    // Capacity is only for the fixed built-in animations. A paused clip retains its slot.
    pub fn schedule(&mut self) -> Vec<Id> {
        let mut playing = 0;
        for task in &mut self.tasks {
            if matches!(task.phase(), Some(Phase::Playing | Phase::Paused)) {
                if playing >= self.limit {
                    task.set_phase(Phase::Waiting)
                } else {
                    playing += 1
                }
            }
        }
        let mut started = vec![];
        for task in &mut self.tasks {
            if playing >= self.limit {
                break;
            }
            if task.phase() == Some(Phase::Waiting) {
                if task
                    .playback
                    .as_ref()
                    .is_some_and(|p| p.queued_while_paused)
                {
                    task.set_phase(Phase::Paused)
                } else {
                    task.set_phase(Phase::Playing);
                    started.push(task.id);
                }
                playing += 1;
            }
        }
        started
    }
    pub fn remove(&mut self, now: Instant) {
        let ids = self.selection();
        if ids.is_empty() {
            return;
        }
        let mut slots = vec![];
        for i in (0..self.tasks.len()).rev() {
            if ids.contains(&self.tasks[i].id) {
                slots.push((i, self.tasks.remove(i)));
            }
        }
        slots.reverse();
        self.removed = Some(Removal {
            slots,
            until: now + Duration::from_secs(5),
        });
        self.marks.retain(|id| !ids.contains(id));
        self.row = self.row.min(self.tasks.len().saturating_sub(1));
        if self.active.is_some() {
            self.active = self.tasks.get(self.row).map(|t| t.id);
        }
        self.schedule();
    }
    pub fn can_undo(&self, now: Instant) -> bool {
        self.removed.as_ref().is_some_and(|r| now < r.until)
    }
    pub fn expire(&mut self, now: Instant) -> bool {
        if self.removed.is_some() && !self.can_undo(now) {
            self.removed = None;
            true
        } else {
            false
        }
    }
    pub fn active_live_count(&self) -> usize {
        self.tasks
            .iter()
            .filter(|t| t.live.as_ref().is_some_and(LiveRun::is_active))
            .count()
    }

    pub fn queued_live_count(&self) -> usize {
        self.tasks
            .iter()
            .filter(|t| t.queued_config.is_some())
            .count()
    }

    pub fn schedule_live(&mut self, rt: &SharedRuntime) -> Vec<Id> {
        let mut active = self.active_live_count();
        let mut started = Vec::new();
        for task in &mut self.tasks {
            if active >= self.limit {
                break;
            }
            if let Some(config) = task.queued_config.take() {
                let control =
                    RunControl::new(config.execution.concurrency, config.execution.rate_per_sec);
                let progress = ProgressReporter::new(0, false);
                task.live = Some(LiveRun::new(
                    config.clone(),
                    control.clone(),
                    progress.clone(),
                ));
                task.source = Source::Live;
                task.tab = Tab::Results;
                rt.spawn_run(task.id, config, control, progress);
                started.push(task.id);
                active += 1;
            }
        }
        started
    }

    pub fn output_conflict(&self, self_id: Id, cfg: &Config) -> Option<String> {
        let candidate_paths = collect_output_paths(cfg);
        if candidate_paths.is_empty() {
            return None;
        }
        for other in &self.tasks {
            if other.id == self_id || !other.is_live_active() {
                continue;
            }
            let other_cfg = other
                .live
                .as_ref()
                .and_then(|l| l.config.as_ref())
                .or(other.queued_config.as_ref());
            if let Some(ocfg) = other_cfg {
                for p in collect_output_paths(ocfg) {
                    if candidate_paths.iter().any(|cp| paths_equal(cp, &p)) {
                        return Some(other.label(Lang::En));
                    }
                }
            }
        }
        None
    }

    pub fn same_host_warning(&self, self_id: Id, plan: &Plan) -> Option<String> {
        let PlanHosts::Fixed(hosts) = &plan.hosts else {
            return None;
        };
        for other in &self.tasks {
            if other.id == self_id || !other.is_live_active() {
                continue;
            }
            if let Some(PlanHosts::Fixed(oh)) = other
                .live
                .as_ref()
                .and_then(|l| l.plan.as_ref())
                .map(|p| &p.hosts)
            {
                if hosts.iter().any(|h| oh.contains(h)) {
                    return Some(other.label(Lang::En));
                }
            }
        }
        None
    }

    pub fn total_fd_estimate(&self) -> Option<(usize, usize)> {
        let mut total_req = 0usize;
        let mut soft = None;
        for task in &self.tasks {
            if !task.is_live_active() {
                continue;
            }
            if let Some(cfg) = task.live.as_ref().and_then(|l| l.config.as_ref()) {
                if let Some(plan) = crate::runtime_limits::estimate_fd_plan(cfg) {
                    total_req = total_req.saturating_add(plan.required_soft_limit);
                    soft = Some(plan.soft_limit);
                }
            }
        }
        soft.map(|s| (total_req, s))
    }

    pub fn enforce_raw_budget(&mut self) {
        let mut total: usize = self
            .tasks
            .iter()
            .filter_map(|t| t.live.as_ref())
            .map(|l| l.raw_bytes)
            .sum();
        if total <= GLOBAL_RAW_BUDGET_BYTES {
            return;
        }
        let mut need = total - GLOBAL_RAW_BUDGET_BYTES;
        // Evict finished tasks first, then active tasks.
        for only_finished in [true, false] {
            for task in &mut self.tasks {
                if need == 0 {
                    return;
                }
                if let Some(live) = task.live.as_mut() {
                    if only_finished && live.is_active() {
                        continue;
                    }
                    let freed = live.evict_raw(need);
                    need = need.saturating_sub(freed);
                    total = total.saturating_sub(freed);
                }
            }
        }
        let _ = total;
    }

    pub fn undo(&mut self) {
        if let Some(r) = self.removed.take() {
            let first = r.slots[0].0;
            for (index, task) in r.slots {
                let pos = index.min(self.tasks.len());
                self.tasks.insert(pos, task);
            }
            self.show(first + 1);
            self.schedule();
        }
    }
}

fn collect_output_paths(cfg: &Config) -> Vec<String> {
    [
        cfg.output.path.as_ref(),
        cfg.output.output_directory.as_ref(),
        cfg.output.error_log.as_ref(),
        cfg.output.summary_json.as_ref(),
    ]
    .into_iter()
    .flatten()
    .cloned()
    .collect()
}

fn paths_equal(a: &str, b: &str) -> bool {
    let pa = Path::new(a);
    let pb = Path::new(b);
    pa == pb
        || pa
            .canonicalize()
            .is_ok_and(|ca| pb.canonicalize().is_ok_and(|cb| ca == cb))
}
