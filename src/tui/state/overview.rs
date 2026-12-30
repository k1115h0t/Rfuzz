use super::super::{
    i18n::{self as m, Label, Lang},
    manager::Manager,
};
use super::{
    playback::Phase,
    task::{Id, Task},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Column {
    Order,
    Name,
    Status,
    Progress,
    Rate,
    Requests,
    Matched,
    Errors,
    Time,
    Eta,
}
impl Column {
    pub const ALL: [Column; 10] = [
        Self::Order,
        Self::Name,
        Self::Status,
        Self::Progress,
        Self::Rate,
        Self::Requests,
        Self::Matched,
        Self::Errors,
        Self::Time,
        Self::Eta,
    ];
    pub fn label(self) -> Label {
        [
            m::ORDER,
            m::NAME,
            m::STATUS,
            m::PROGRESS,
            m::RATE,
            m::REQUESTS,
            m::MATCHED,
            m::ERRORS,
            m::ELAPSED,
            m::REMAIN,
        ][self as usize]
    }
    fn value(self, t: &Task) -> Option<u64> {
        let s = t.data.as_ref()?;
        Some(match self {
            Self::Progress => ((u128::from(s.completed) * 10000).checked_div(s.total.into())?)
                .min(u64::MAX.into()) as u64,
            Self::Requests => s.requests,
            Self::Matched => s.matched,
            Self::Errors => s.errors,
            Self::Rate => t.playback.as_ref()?.rate(),
            Self::Time => t.playback.as_ref()?.elapsed(),
            Self::Eta => t
                .playback
                .as_ref()
                .filter(|p| p.phase == Phase::Playing)?
                .remaining(),
            _ => return None,
        })
    }
}

impl Manager {
    pub fn sort_by(&mut self, field: Column) {
        self.desc = self.sort == field && !self.desc && field != Column::Order;
        self.sort = field;
    }
    pub fn sorted(&self, lang: Lang) -> Vec<usize> {
        let mut index: Vec<usize> = (0..self.tasks.len()).collect();
        if self.sort == Column::Order {
            return index;
        }
        let field = self.sort;
        match field {
            Column::Name => index.sort_by_cached_key(|&i| self.tasks[i].label(lang).to_lowercase()),
            Column::Status => index.sort_by_key(|&i| lang.t(self.tasks[i].status())),
            _ => index.sort_by_key(|&i| field.value(&self.tasks[i])),
        }
        if self.desc {
            index.reverse()
        }
        index
    }
    pub fn move_overview(&mut self, n: isize, lang: Lang) {
        let sorted = self.sorted(lang);
        let position = sorted
            .iter()
            .position(|&i| i == self.row)
            .unwrap_or_default();
        let new = position
            .saturating_add_signed(n)
            .min(sorted.len().saturating_sub(1));
        self.row = sorted.get(new).copied().unwrap_or_default();
    }
    pub fn mark(&mut self) {
        if let Some(id) = self.task().map(|t| t.id) {
            if let Some(index) = self.marks.iter().position(|&n| n == id) {
                self.marks.remove(index);
            } else {
                self.marks.push(id)
            }
        }
    }
    pub fn selection(&self) -> Vec<Id> {
        if self.active.is_none() && !self.marks.is_empty() {
            self.marks.clone()
        } else {
            self.task().map(|t| vec![t.id]).unwrap_or_default()
        }
    }
    pub fn in_selection(&self, id: Id) -> bool {
        if self.active.is_none() && !self.marks.is_empty() {
            self.marks.contains(&id)
        } else {
            self.task().is_some_and(|t| t.id == id)
        }
    }
    pub fn is_reading(&self) -> bool {
        self.active.is_some()
            && self
                .task()
                .is_some_and(|t| t.tab == super::task::Tab::Results)
    }
    pub fn mark_seen(&mut self) {
        if self.is_reading() {
            if let Some(task) = self.task_mut() {
                task.unread = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sorting_preserves_identity_sidebar_order_and_marks() {
        let mut m = Manager::default();
        m.demo();
        m.mark();
        let id = m.task().unwrap().id;
        let before = m.tasks.iter().map(|t| t.id).collect::<Vec<_>>();
        m.sort_by(Column::Name);
        m.sort_by(Column::Name);
        assert_eq!(m.sorted(Lang::En), [2, 1, 0]);
        m.move_overview(-1, Lang::En);
        assert_eq!(m.row, 1);
        assert_eq!(m.selection(), [id]);
        m.mark();
        assert_eq!(m.marks.len(), 2);
        assert_eq!(m.tasks.iter().map(|t| t.id).collect::<Vec<_>>(), before);
    }
}
