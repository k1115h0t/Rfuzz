use super::super::state::compare::Comparison;
use super::*;
use ratatui::widgets::{Cell, Row, Table};

impl Ui<'_, '_> {
    pub(super) fn compare(&mut self, area: Rect, c: &Comparison) {
        let inner = self.popup(area, m::COMPARE, 80, 24);
        let [first, second, body, state, footer] =
            Layout::vertical([Length(1), Length(1), Min(3), Length(1), Length(1)]).areas(inner);
        for (i, slot) in [first, second].into_iter().enumerate() {
            let (suffix, label) = [("A", m::CURRENT), ("B", m::BASE)][i];
            let name = clip(&c.sides[i].0, slot.width.saturating_sub(15));
            self.line(
                slot,
                vec![
                    format!(" {suffix}  {}  ", self.t(label)).fg(self.th.dim),
                    Span::raw(name),
                ],
            );
        }
        let (a, b, delta) = c.values(c.cursor);
        let change = |n: i128| {
            if n > 0 {
                format!("+{}", number(n))
            } else {
                number(n)
            }
        };
        let missing = self.dash();
        let percent = |a: Option<u64>, b: Option<u64>| {
            a.zip(b)
                .and_then(|(a, b)| Comparison::change_pct(a, b))
                .unwrap_or_else(|| missing.to_owned())
        };
        if c.detail {
            let lines = [
                format!(" {}", self.t(FIELDS[c.cursor])),
                format!(
                    " A    {}",
                    a.map(number).unwrap_or_else(|| missing.to_owned())
                ),
                format!(
                    " B    {}",
                    b.map(number).unwrap_or_else(|| missing.to_owned())
                ),
                format!(
                    " {}  {}",
                    self.t(m::CHANGE),
                    delta.map(change).unwrap_or_else(|| missing.to_owned())
                ),
                format!(" {}    {}", self.t(m::PERCENT), percent(a, b)),
            ];
            self.f.render_widget(
                Paragraph::new(lines.into_iter().map(Line::from).collect::<Vec<_>>()),
                body,
            );
        } else {
            let [_, scroll] = Layout::vertical([Length(1), Min(0)]).areas(body);
            let body = Self::data_area(body, scroll.height, FIELDS.len());
            let [_, list] = Layout::vertical([Length(1), Min(0)]).areas(body);
            let width = if inner.width >= 72 { 13 } else { 9 };
            let widths = [
                Length(1),
                Min(9),
                Length(width),
                Length(width),
                Length(width + 1),
                Length(width + 1),
            ];
            let header = Row::new(
                ["", self.t(m::METRIC), "A", "B", "A-B", self.t(m::PERCENT)]
                    .into_iter()
                    .enumerate()
                    .map(|(i, l)| {
                        Cell::from(if i < 2 {
                            Line::from(l)
                        } else {
                            Line::from(l).right_aligned()
                        })
                    }),
            )
            .style(Style::new().fg(self.th.dim));
            let range = window(c.cursor, FIELDS.len(), list.height);
            let mut data = vec![];
            for (i, &r) in range.clone().zip(rows(list, range.len()).iter()) {
                let active = c.cursor == i;
                let (a, b, d) = c.values(i);
                let count = |v: Option<u64>| {
                    v.map(|n| compact(n, width as usize))
                        .unwrap_or_else(|| missing.to_owned())
                };
                let delta = d
                    .map(|v| {
                        if change(v).len() > width as usize + 1 {
                            format!(
                                "{}{}",
                                if v < 0 { "-" } else { "+" },
                                compact(v.unsigned_abs() as u64, width as usize)
                            )
                        } else {
                            change(v)
                        }
                    })
                    .unwrap_or_else(|| missing.to_owned());
                let rate = percent(a, b);
                let rate = if rate.len() > width as usize + 1 {
                    if self.a.ascii {
                        "..."
                    } else {
                        "…"
                    }
                } else {
                    rate.as_str()
                };
                let col = if d == Some(0) || d.is_none() {
                    self.th.dim
                } else {
                    self.th.text
                };
                let row = Row::new(vec![
                    Cell::from(self.mark(active).fg(self.th.accent)),
                    Cell::from(self.t(FIELDS[i])),
                    Cell::from(Line::from(count(a)).right_aligned()),
                    Cell::from(Line::from(count(b)).right_aligned()),
                    Cell::from(Line::from(delta.fg(col)).right_aligned()),
                    Cell::from(Line::from(rate.to_owned().fg(col)).right_aligned()),
                ]);
                data.push(if active {
                    row.style(self.th.selected())
                } else {
                    row
                });
                self.bind(r, Action::Select(i));
            }
            self.f
                .render_widget(Table::new(data, widths).header(header), body);
            self.scroll(scroll, FIELDS.len(), c.cursor);
        }
        self.line(state, format!(" {}", self.t(m::FROZEN)).fg(self.th.dim));
        self.buttons(
            footer,
            &[
                ("s", m::SWAP, Action::Swap),
                (
                    "Enter",
                    if c.detail { m::BACK } else { m::DETAIL },
                    Action::Accept,
                ),
                ("Esc", m::BACK, Action::Dismiss),
            ],
            true,
        )
    }
}
