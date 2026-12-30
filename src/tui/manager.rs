//! Stable identities keep tabs and selections with the correct local document.
use super::{
    i18n::{self as m, Lang},
    report::Summary,
    state::task::{Id, Source, Tab, Task},
};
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
            && self
                .task()
                .is_some_and(|t| t.data.is_none() && t.source == Source::Blank)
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
            new.source = original.source.clone();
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
