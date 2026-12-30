use super::*;
use ratatui::widgets::{Cell, LineGauge, Row, Table, Wrap};

impl Ui<'_, '_> {
    pub(super) fn preview(&mut self, r: Rect, t: &Task) {
        if t.playback.is_some() && r.width > 56 {
            self.demo_panel(r, t);
            return;
        }
        let title = clip(&t.label(self.a.lang), r.width.saturating_sub(6));
        let body = self.panel(r, &title, false);
        let (icon, c) = self.status(t);
        let mut lines = vec![Line::from(format!(" {icon} {}", self.t(t.status())).fg(c))];
        if let Some(s) = &t.data {
            lines.push(Line::from(format!(
                " {}  {} / {}     {}  {}",
                self.t(m::DONE),
                number(s.completed),
                number(s.total),
                self.t(m::ERRORS),
                number(s.errors)
            )));
        } else {
            lines.push(Line::from(
                format!(" {}", self.t(m::NEED_FILE)).fg(self.th.warn),
            ));
        }
        let source = match &t.source {
            Source::File(p) => clean(&p.to_string_lossy()),
            _ => self.t(m::READ_ONLY).to_owned(),
        };
        lines.push(Line::from(format!(" {source}").fg(self.th.dim)));
        self.f
            .render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), body);
    }
    pub(super) fn setup(&mut self, r: Rect, t: &Task) {
        let [left, form, right] = Layout::horizontal([
            Length(if self.wide { 14 } else { 0 }),
            Min(20),
            Length(if self.wide { 32 } else { 0 }),
        ])
        .areas(r);
        if self.wide {
            let menu = self.panel(left, self.t(m::GROUPS), false);
            let groups = [m::SOURCE, m::TASK];
            let mut lines = vec![];
            for (i, g) in groups.into_iter().enumerate() {
                let active = (t.cursor() == 3) == (i == 1);
                lines.push(Line::from(
                    format!("{} {}", self.mark(active), self.t(g)).fg(if active {
                        self.th.accent
                    } else {
                        self.th.dim
                    }),
                ));
            }
            self.f.render_widget(Paragraph::new(lines), menu);
            self.preview(right, t);
        }
        let inside = self.panel(form, self.t(m::START), true);
        let [list, description] = Layout::vertical([Length(4), Min(1)]).areas(inside);
        let hints = [m::CHOOSE, m::PASTE_HINT, m::DEMO_HINT, m::RENAME_HINT];
        for (i, (cmd, area)) in self
            .a
            .setup_actions()
            .into_iter()
            .zip(rows(list, 4).iter())
            .enumerate()
        {
            let active = i == t.cursor();
            let line = Line::from(vec![
                self.mark(active).fg(self.th.accent),
                format!(" {:<5}", cmd.key()).fg(self.th.accent),
                Span::raw(self.t(cmd.spec().label)),
            ]);
            self.line(
                *area,
                if active {
                    line.style(self.th.selected())
                } else {
                    line
                },
            );
            self.bind(*area, Action::Run(cmd));
        }
        let hint = if t.cursor() == 0 && matches!(t.source, Source::File(_)) {
            m::READ_ONLY
        } else {
            hints[t.cursor()]
        };
        let lines = vec![
            Line::from(""),
            Line::from(format!(" {}", self.t(hint)).fg(self.th.dim)),
            Line::from(""),
            Line::from(format!(
                " {}  {}",
                self.t(m::NAME),
                clean(&t.label(self.a.lang))
            )),
        ];
        self.f.render_widget(
            Paragraph::new(lines).wrap(Wrap { trim: false }),
            description,
        );
    }
    fn progress(&mut self, r: Rect, s: &super::super::report::Summary) {
        let text = format!(
            " {} / {}  {} ",
            number(s.completed),
            number(s.total),
            pct(s.completed, s.total, self.dash())
        );
        if s.total == 0 || s.completed > s.total {
            self.line(r, text);
            return;
        }
        let ratio = s.completed as f64 / s.total as f64;
        if self.a.ascii {
            let cells = (r.width as usize).saturating_sub(text.len());
            let n = (ratio * cells as f64).round() as usize;
            self.line(
                r,
                vec![
                    "=".repeat(n).fg(self.th.ok),
                    "-".repeat(cells - n).fg(self.th.faint),
                    Span::raw(text),
                ],
            );
        } else {
            let gauge = LineGauge::default()
                .ratio(ratio)
                .label(text)
                .filled_style(Style::new().fg(self.th.ok))
                .unfilled_style(Style::new().fg(self.th.faint));
            self.f.render_widget(gauge, r)
        }
    }
    pub(super) fn metrics(&mut self, r: Rect, t: &Task) {
        let Some(s) = t.data.as_ref() else {
            self.line(r, self.t(m::NO_DATA).fg(self.th.dim));
            return;
        };
        let errors = t.tab == Tab::Errors;
        if errors && s.error_counts.is_none() {
            self.line(r, self.t(m::NO_BREAKDOWN).fg(self.th.dim));
            return;
        }
        let [top, summary_line, body] = Layout::vertical([
            Length(u16::from(!self.compact)),
            Length(u16::from(!self.compact && t.playback.is_some())),
            Min(0),
        ])
        .areas(r);
        if !summary_line.is_empty() {
            self.demo_stats(summary_line, t);
        }
        if !top.is_empty() {
            if errors {
                self.line(
                    top,
                    format!(" {}  {}", self.t(m::ERRORS), number(s.errors)).fg(self.th.err),
                );
            } else {
                self.progress(top, s);
            }
        }
        let show_timeline = t.playback.is_some() && !self.compact && body.height >= 15;
        let [body, timeline] = Layout::vertical([
            Min(11),
            Length(if show_timeline {
                body.height.saturating_sub(11).min(10)
            } else {
                0
            }),
        ])
        .areas(body);
        if show_timeline {
            self.timeline(timeline, t, errors)
        }
        let [table, detail] =
            Layout::horizontal([Min(10), Length(if self.wide { 38 } else { 0 })]).areas(body);
        let inside = self.panel(table, self.t(t.tab.label()), true);
        let [_, list] = Layout::vertical([Length(1), Min(1)]).areas(inside);
        let start = if errors { 7 } else { 0 };
        let range = window(t.cursor(), t.len(), list.height);
        let targets = rows(list, range.len());
        let mut values = vec![];
        let bar = table.width >= 47;
        let digits = if table.width >= 72 { 26 } else { 15 };
        for (n, &slot) in range.zip(targets.iter()) {
            let i = start + n;
            let active = t.cursor() == n;
            let v = s.number(i).unwrap_or(0);
            let (_, d) = s.denominator(i);
            let col = if v == 0 {
                self.th.dim
            } else if errors || i == 5 {
                self.th.err
            } else {
                self.th.text
            };
            let mut cells = vec![
                Cell::from(self.mark(active).fg(self.th.accent)),
                Cell::from(self.t(FIELDS[i])),
                Cell::from(Line::from(compact(v, digits).fg(col)).right_aligned()),
                Cell::from(Line::from(pct(v, d, self.dash()).fg(self.th.dim)).right_aligned()),
            ];
            if bar {
                let size = if d > 0 && v <= d {
                    (v as f64 / d as f64 * 10.).round() as usize
                } else {
                    0
                };
                cells.push(Cell::from(self.sym("━", "=").repeat(size).fg(if errors {
                    self.th.err
                } else {
                    self.th.faint
                })));
            }
            let row = Row::new(cells);
            values.push(if active {
                row.style(self.th.selected())
            } else {
                row
            });
            self.bind(slot, Action::Select(n));
        }
        let mut widths = vec![Length(1), Min(9), Length(digits as u16), Length(9)];
        if bar {
            widths.push(Length(10))
        }
        let heading = Row::new(vec![
            Cell::from(""),
            Cell::from(self.t(m::METRIC)),
            Cell::from(Line::from(self.t(m::COUNT)).right_aligned()),
            Cell::from(Line::from(self.t(m::SHARE)).right_aligned()),
        ])
        .style(Style::new().fg(self.th.dim));
        self.f
            .render_widget(Table::new(values, widths).header(heading), inside);
        self.scroll(list, t.len(), t.cursor());
        if self.wide {
            let panel = self.panel(detail, self.t(m::DETAIL), false);
            self.detail(panel, t);
        }
    }
    pub(super) fn detail(&mut self, r: Rect, t: &Task) {
        if t.tab == Tab::Logs {
            if let Some(event) = t.logs.get(t.cursor()) {
                self.line(
                    r,
                    format!(" {}   {}", time(event.elapsed), self.t(event.label)),
                )
            }
            return;
        }
        let Some(s) = &t.data else { return };
        let i = t.cursor() + if t.tab == Tab::Errors { 7 } else { 0 };
        let Some(v) = s.number(i) else { return };
        let (l, d) = s.denominator(i);
        let mut lines = vec![
            Line::from(format!(" {}", self.t(FIELDS[i])).fg(self.th.accent)),
            Line::from(format!(" {}", number(v))),
            Line::from(""),
            Line::from(format!(" {}  {}", self.t(l), pct(v, d, self.dash())).fg(self.th.dim)),
            Line::from(format!(" {} / {}", number(v), number(d))),
        ];
        if t.tab == Tab::Errors && s.errors == 0 {
            lines.push(Line::from(self.t(m::NO_ERRORS).fg(self.th.ok)))
        }
        lines.push(Line::from(""));
        lines.push(Line::from(
            format!(" {}", self.t(m::SOURCE)).fg(self.th.dim),
        ));
        lines.push(Line::from(match &t.source {
            Source::File(p) => clean(&p.to_string_lossy()),
            _ => t.label(self.a.lang),
        }));
        self.f
            .render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), r);
    }
    pub(super) fn logs(&mut self, r: Rect, t: &Task) {
        let inside = self.panel(r, self.t(m::LOGS), true);
        let [head, body] = Layout::vertical([Length(1), Min(0)]).areas(inside);
        self.line(
            head,
            format!("  +{}     {}", self.t(m::TIME), self.t(m::EVENT)).fg(self.th.dim),
        );
        let range = window(t.cursor(), t.logs.len(), body.height);
        for (i, &slot) in range.clone().zip(rows(body, range.len()).iter()) {
            let event = &t.logs[i];
            let active = i == t.cursor();
            let line = Line::from(vec![
                self.mark(active).fg(self.th.accent),
                format!(" +{}   ", time(event.elapsed)).fg(self.th.dim),
                self.t(event.label).fg(if event.warning {
                    self.th.warn
                } else {
                    self.th.text
                }),
            ]);
            self.line(
                slot,
                if active {
                    line.style(self.th.selected())
                } else {
                    line
                },
            );
            self.bind(slot, Action::Select(i))
        }
        self.scroll(body, t.logs.len(), t.cursor())
    }
}
