//! Stable identities keep tabs and selections with the correct local document.
use super::{
    i18n::{self as m, Lang},
    report::Summary,
    state::task::{Id, Source, Tab, Task},
};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Manager {
    pub tasks: Vec<Task>,
    // None selects the overview, whose cursor is independent of the sidebar.
    pub active: Option<Id>,
    pub row: usize,
    next: Id,
    removed: Option<(usize, Task, Instant)>,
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
        self.active.is_some()
            && self
                .task()
                .is_some_and(|t| t.data.is_none() && t.source == Source::Blank && !t.dirty)
    }
    pub fn load(&mut self, source: Source, summary: Summary) {
        if !self.empty_slot() {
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
            new.name = format!("{} {}", original.label(lang), lang.t(m::COPY));
            new.source = original.source.clone();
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
        for index in 0..3 {
            if !self.empty_slot() {
                let t = self.fresh();
                self.append(t);
            }
            self.task_mut().unwrap().play(index, true);
        }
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
    pub fn remove(&mut self, now: Instant) {
        let i = self.current();
        if i >= self.tasks.len() {
            return;
        }
        let t = self.tasks.remove(i);
        self.removed = Some((i, t, now + Duration::from_secs(5)));
        self.row = i.min(self.tasks.len().saturating_sub(1));
        if self.active.is_some() {
            self.active = self.tasks.get(self.row).map(|t| t.id);
        }
    }
    pub fn can_undo(&self, now: Instant) -> bool {
        self.removed
            .as_ref()
            .is_some_and(|(_, _, until)| now < *until)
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
        if let Some((index, task, _)) = self.removed.take() {
            let i = index.min(self.tasks.len());
            self.tasks.insert(i, task);
            self.show(i + 1);
        }
    }
}
