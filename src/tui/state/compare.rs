use super::super::{
    action::Action,
    i18n::{self as m, Label, Lang},
    report::Summary,
};
use super::{
    app::App,
    dialog::Dialog,
    task::{Id, Task, FIELDS},
};

pub struct Comparison {
    pub sides: [(String, Summary); 2],
    pub cursor: usize,
    pub detail: bool,
}
impl Comparison {
    fn new(a: &Task, b: &Task, l: Lang) -> Option<Self> {
        let sides = [(a.label(l), a.data.clone()?), (b.label(l), b.data.clone()?)];
        let cursor = [5, 1, 3, 2, 4, 6, 0]
            .into_iter()
            .find(|&n| sides[0].1.number(n) != sides[1].1.number(n))
            .unwrap_or(0);
        Some(Self {
            sides,
            cursor,
            detail: false,
        })
    }
    pub fn values(&self, i: usize) -> (Option<u64>, Option<u64>, Option<i128>) {
        let a = self.sides[0].1.number(i);
        let b = self.sides[1].1.number(i);
        let change = a.zip(b).map(|(a, b)| i128::from(a) - i128::from(b));
        (a, b, change)
    }
    pub fn change_pct(a: u64, b: u64) -> Option<String> {
        if b == 0 {
            return None;
        }
        let abs = u128::from(a.abs_diff(b));
        let tenths = (abs * 1000 + u128::from(b) / 2) / u128::from(b);
        let sign = if a > b {
            "+"
        } else if b > a {
            "-"
        } else {
            ""
        };
        if tenths == 0 && a != b {
            return Some(format!("{sign}<0.1%"));
        }
        Some(format!("{sign}{}.{:01}%", tenths / 10, tenths % 10))
    }
    pub fn act(&mut self, act: Action) {
        match act {
            Action::Move(n) => {
                self.cursor = self.cursor.saturating_add_signed(n).min(FIELDS.len() - 1)
            }
            Action::Swap => self.sides.swap(0, 1),
            Action::Select(i) => self.cursor = i.min(FIELDS.len() - 1),
            Action::Accept => self.detail = !self.detail,
            _ => {}
        }
    }
}
impl App {
    pub fn compare_disabled(&self) -> Option<Label> {
        let m = &self.manager;
        if m.active.is_none() && !m.marks.is_empty() {
            if m.marks.len() > 2 {
                return Some(m::COMPARE_HINT);
            }
            if m.tasks
                .iter()
                .any(|t| m.marks.contains(&t.id) && t.data.is_none())
            {
                return Some(m::NEED_DATA);
            }
        } else if m.task().is_none_or(|t| t.data.is_none()) {
            return Some(m::NEED_DATA);
        }
        None
    }
    pub fn compare(&mut self) {
        if let Some(why) = self.compare_disabled() {
            self.fail(why);
            return;
        }
        let m = &self.manager;
        let marked = if m.active.is_none() {
            m.marks.as_slice()
        } else {
            &[]
        };
        let Some(first) = marked.first().copied().or_else(|| m.task().map(|t| t.id)) else {
            return;
        };
        let choices = if marked.len() == 2 {
            vec![marked[1]]
        } else {
            m.tasks
                .iter()
                .filter(|t| t.id != first && t.data.is_some())
                .map(|t| t.id)
                .collect()
        };
        match choices.as_slice() {
            [] => {
                self.browse(false);
                self.pending_baseline = Some(first);
            }
            [second] => self.show_comparison(first, *second),
            _ => self.dialog = Some(Dialog::Baseline(first, choices, 0)),
        }
    }
    pub fn show_comparison(&mut self, first: Id, second: Id) {
        let m = &self.manager;
        let (Some(a), Some(b)) = (m.index(first), m.index(second)) else {
            return;
        };
        if let Some(pair) = Comparison::new(&m.tasks[a], &m.tasks[b], self.lang) {
            self.dialog = Some(Dialog::Compare(Box::new(pair)));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn percentages_do_not_lose_small_differences_or_divide_by_zero() {
        let pct = Comparison::change_pct;
        assert_eq!(pct(1, 0), None);
        assert_eq!(pct(8, 20).as_deref(), Some("-60.0%"));
        assert_eq!(pct(u64::MAX - 1, u64::MAX).as_deref(), Some("-<0.1%"));
        assert_eq!(
            pct(u64::MAX, 1).as_deref(),
            Some("+1844674407370955161400.0%")
        );
    }
}
