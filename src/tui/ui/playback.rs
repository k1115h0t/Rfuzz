use super::*;
use ratatui::widgets::{Cell, Row, Sparkline, Table};

impl Ui<'_, '_> {
    pub(super) fn demo_stats(&mut self, area: Rect, t: &Task) {
        let Some(p) = &t.playback else { return };
        let [stats, history] = Layout::horizontal([
            Min(1),
            Length(if self.a.ascii || area.width <= 59 {
                0
            } else {
                area.width.saturating_sub(59).min(60)
            }),
        ])
        .areas(area);
        let line = Line::from(vec![
            format!(" {}  {} ", self.t(m::SAMPLE), p.speed_label()).fg(self.th.dim),
            format!("  {}  {}/s", self.t(m::RATE), p.rate()).fg(self.status(t).1),
            format!(
                "   {} {}   {} {}",
                self.t(m::ELAPSED),
                time(p.elapsed()),
                self.t(m::REMAIN),
                if p.phase == Phase::Playing {
                    time(p.remaining())
                } else {
                    self.dash().to_owned()
                }
            )
            .fg(self.th.dim),
        ]);
        self.line(stats, line);
        if !history.is_empty() {
            let data = p.history();
            let start = data.len().saturating_sub(history.width as usize);
            self.f.render_widget(
                Sparkline::default()
                    .data(&data[start..])
                    .style(Style::new().fg(self.th.dim)),
                history,
            );
        }
    }
    pub(super) fn demo_panel(&mut self, r: Rect, t: &Task) {
        let Some(p) = &t.playback else { return };
        let title = format!(
            "{}   {}  {}",
            t.label(self.a.lang),
            self.t(t.status()),
            self.t(m::HISTORY)
        );
        let inner = self.panel(r, &title, false);
        let [stats, chart, info] = Layout::vertical([Length(1), Min(0), Length(1)]).areas(inner);
        let [short, _] = Layout::horizontal([Max(59), Min(0)]).areas(stats);
        self.demo_stats(short, t);
        if self.a.ascii {
            if let Some(s) = &t.data {
                self.line(
                    chart,
                    format!(" {} / {}", number(s.completed), number(s.total)).fg(self.th.dim),
                )
            }
        } else if !chart.is_empty() {
            let history = p.history();
            self.f.render_widget(
                Sparkline::default()
                    .data(&history)
                    .style(Style::new().fg(self.th.dim)),
                chart,
            );
        }
        self.line(info, format!(" {}", self.t(m::SIMULATED)).fg(self.th.dim));
    }
    pub(super) fn timeline(&mut self, r: Rect, t: &Task, errors: bool) {
        let Some(p) = &t.playback else { return };
        let title = format!("{}   /   {}", self.t(m::SAMPLE), self.t(m::TIMELINE));
        let inside = self.panel(r, &title, false);
        let metrics = if errors {
            [5, 7, 8, 9, 14]
        } else {
            [1, 3, 4, 5, 6]
        };
        let mut header = vec![Cell::from(self.t(m::TIME))];
        header.extend(
            metrics
                .iter()
                .map(|&id| Cell::from(Line::from(self.t(FIELDS[id])).right_aligned())),
        );
        let now = p.elapsed();
        let n = (inside.height.saturating_sub(1) as u64).min(now + 1);
        let rows = (0..n).map(|offset| {
            let at = now - offset;
            let s = p.at(at as f64);
            let mut cells = vec![Cell::from(time(at).fg(self.th.dim))];
            cells.extend(metrics.map(|id| {
                Cell::from(Line::from(number(s.number(id).unwrap_or(0))).right_aligned())
            }));
            Row::new(cells)
        });
        let table = Table::new(
            rows,
            [Length(8), Fill(1), Fill(1), Fill(1), Fill(1), Fill(1)],
        )
        .header(Row::new(header).style(Style::new().fg(self.th.dim)));
        self.f.render_widget(table, inside);
    }
}
