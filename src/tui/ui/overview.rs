use super::super::state::overview::Column;
use super::*;
use ratatui::widgets::{Cell, Row, Table};

impl Ui<'_, '_> {
    fn fields(&self, r: Rect) -> Vec<(Column, u16)> {
        use Column::*;
        let has_demo = self.a.manager.tasks.iter().any(|t| t.playback.is_some());
        let mut cols = vec![(Order, 2), (Name, 0), (Status, 11), (Progress, 9)];
        if has_demo && r.width >= 88 {
            cols.push((Rate, 8))
        }
        if r.width >= 70 {
            cols.push((Requests, 10))
        }
        cols.extend([(Matched, 8), (Errors, 7)]);
        if has_demo && r.width >= 88 {
            cols.extend([(Time, 8), (Eta, 6)])
        }
        cols
    }
    fn field(&self, col: Column, t: &Task, active: bool) -> Cell<'static> {
        use Column::*;
        let s = t.data.as_ref();
        let p = t.playback.as_ref();
        let marked = self.a.manager.marks.contains(&t.id);
        let value = match col {
            Order => {
                return Cell::from(
                    format!(
                        "{}{}",
                        self.mark(active),
                        if marked { self.sym("★", "+") } else { " " }
                    )
                    .fg(self.th.accent),
                )
            }
            Name => return Cell::from(clean(&t.label(self.a.lang))),
            Status => {
                return Cell::from(
                    format!("{} {}", self.status(t).0, self.t(t.status())).fg(self.status(t).1),
                )
            }
            Progress => s.map(|x| pct(x.completed, x.total, self.dash())),
            Rate => p
                .filter(|v| v.phase == Phase::Playing)
                .map(|p| format!("{}/s", p.rate())),
            Requests => s.map(|x| compact(x.requests, 10)),
            Matched => s.map(|x| compact(x.matched, 8)),
            Errors => s.map(|x| compact(x.errors, 7)),
            Time => p.map(|p| time(p.elapsed())),
            Eta => p
                .filter(|v| v.phase == Phase::Playing)
                .map(|p| time(p.remaining())),
        };
        Cell::from(Line::from(value.unwrap_or_else(|| self.dash().to_owned())).right_aligned())
    }
    pub(super) fn overview(&mut self, area: Rect) {
        let m = &self.a.manager;
        let mut title = self.t(m::OVERVIEW).to_owned();
        if !m.marks.is_empty() {
            title.push_str(&format!("   {} {}", self.t(m::MARKED), m.marks.len()))
        }
        if m.sort != Column::Order {
            title.push_str(&format!(
                "   {} {} {}",
                self.t(m::SORT_SHORT),
                self.t(m.sort.label()),
                if m.desc {
                    self.sym("↓", "v")
                } else {
                    self.sym("↑", "^")
                }
            ))
        }
        let inside = self.panel(area, &title, !self.a.sidebar);
        if m.tasks.is_empty() {
            self.line(inside, self.t(m::EMPTY).fg(self.th.dim));
            return;
        }
        let [table, detail] =
            Layout::vertical([Min(5), Length(if self.compact { 4 } else { 7 })]).areas(inside);
        let [head, body] = Layout::vertical([Length(1), Min(0)]).areas(table);
        let columns = self.fields(table);
        let widths: Vec<_> = columns
            .iter()
            .map(|&(_, width)| if width == 0 { Min(9) } else { Length(width) })
            .collect();
        let buttons = Layout::horizontal(widths.clone()).spacing(1).split(head);
        let mut header = vec![];
        for ((field, _), &slot) in columns.iter().zip(buttons.iter()) {
            let label = if *field == Column::Order {
                " #"
            } else {
                self.t(field.label())
            };
            let line = Line::from(label).fg(if *field == m.sort {
                self.th.accent
            } else {
                self.th.dim
            });
            let aligned = if (*field as usize) >= 3 {
                line.right_aligned()
            } else {
                line
            };
            header.push(Cell::from(aligned));
            self.bind(slot, Action::Sort(*field));
        }
        let sorted = m.sorted(self.a.lang);
        let pos = sorted.iter().position(|&i| i == m.row).unwrap_or_default();
        let range = window(pos, m.tasks.len(), body.height);
        let mut entries = vec![];
        for (&i, &slot) in sorted[range.clone()]
            .iter()
            .zip(rows(body, range.len()).iter())
        {
            let t = &m.tasks[i];
            let active = i == m.row;
            let row = Row::new(
                columns
                    .iter()
                    .map(|(field, _)| self.field(*field, t, active)),
            );
            entries.push(if active {
                row.style(self.th.selected())
            } else {
                row
            });
            self.bind(slot, Action::Select(i));
            let [mark, _] = Layout::horizontal([Length(2), Min(1)]).areas(slot);
            self.bind(mark, Action::MarkRow(i))
        }
        self.f
            .render_widget(Table::new(entries, widths).header(Row::new(header)), table);
        self.scroll(body, m.tasks.len(), pos);
        if let Some(t) = m.task() {
            self.preview(detail, t)
        }
    }
}
