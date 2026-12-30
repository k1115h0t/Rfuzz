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
        if r.height >= 11 && !self.a.ascii {
            self.expanded_preview(r, t);
            return;
        }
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
    fn expanded_preview(&mut self, r: Rect, t: &Task) {
        let (Some(p), Some(s)) = (&t.playback, &t.data) else {
            return;
        };
        let title = format!(
            "{}   {}  {}",
            self.t(m::PREVIEW),
            clip(&t.label(self.a.lang), r.width.saturating_sub(32)),
            self.t(t.status())
        );
        let inner = self.panel(r, &title, false);
        let [_, body, _] = Layout::horizontal([Length(1), Min(1), Length(1)]).areas(inner);
        let [progress, _, grid, _, note] =
            Layout::vertical([Length(1), Length(1), Min(3), Length(1), Length(1)]).areas(body);
        self.progress(progress, s);
        let [summary, _, plot] = Layout::horizontal([Min(25), Length(3), Max(60)]).areas(grid);
        let [heading, chart] = Layout::vertical([Length(1), Min(0)]).areas(plot);
        self.line(
            heading,
            format!("{}   /   {}", self.t(m::RATE), self.t(m::HISTORY)).fg(self.th.dim),
        );
        let fields = [m::RATE, m::ELAPSED, m::REMAIN, m::SPEED, m::ERRORS];
        let values = [
            format!("{}/s", p.rate()),
            time(p.elapsed()),
            if p.phase == Phase::Playing {
                time(p.remaining())
            } else {
                self.dash().to_string()
            },
            p.speed_label(),
            number(s.errors),
        ];
        for ((field, value), &line) in fields.into_iter().zip(values).zip(rows(summary, 5).iter()) {
            let [name, number] = Layout::horizontal([Fill(1), Fill(1)]).areas(line);
            self.line(name, self.t(field).fg(self.th.dim));
            let tone = if field == m::RATE {
                self.status(t).1
            } else if field == m::ERRORS && s.errors > 0 {
                self.th.err
            } else {
                self.th.text
            };
            self.line(number, Line::from(value.fg(tone)).right_aligned());
        }
        if p.phase == Phase::Waiting {
            self.line(chart, self.t(m::WAIT_TURN).fg(self.th.warn));
        } else {
            let history = p.history();
            let start = history.len().saturating_sub(chart.width as usize);
            let [_, aligned] =
                Layout::horizontal([Min(0), Length(history.len().min(chart.width.into()) as u16)])
                    .areas(chart);
            self.f.render_widget(
                Sparkline::default()
                    .data(&history[start..])
                    .style(Style::new().fg(self.th.dim)),
                aligned,
            );
        }
        self.line(note, self.t(m::SIMULATED).fg(self.th.dim));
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
