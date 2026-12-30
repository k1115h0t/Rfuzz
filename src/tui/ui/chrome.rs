use super::*;
use ratatui::widgets::{Cell, Row, Table, Tabs};
use unicode_width::UnicodeWidthStr;

impl Ui<'_, '_> {
    pub(super) fn header(&mut self, area: Rect) {
        let m = &self.a.manager;
        let right = if area.width >= 100 { 49 } else { 26 };
        let [stats, actions] = Layout::horizontal([Min(1), Length(right)]).areas(area);
        let mut spans = vec![
            " rfuzz  ".fg(self.th.text).bold(),
            self.t(m::LOCAL).fg(self.th.dim),
            format!("   {} {}", self.t(m::TASKS), m.tasks.len()).fg(self.th.text),
        ];
        if !self.compact {
            let count = m.tasks.iter().filter(|t| t.data.is_some()).count();
            spans.push(format!("  {} {}", self.t(m::DRAFT), m.tasks.len() - count).fg(self.th.dim));
        }
        self.line(stats, spans);
        self.hints(
            actions,
            if area.width >= 100 {
                &[Cmd::Language, Cmd::Theme, Cmd::Palette, Cmd::Help]
            } else {
                &[Cmd::Palette, Cmd::Help]
            },
            true,
        );
    }
    pub(super) fn footer(&mut self, r: Rect) {
        use Cmd::*;
        let m = &self.a.manager;
        let tail = if self.a.lang == m::Lang::Zh { 18 } else { 22 };
        let [base, end] = Layout::horizontal([Min(0), Length(tail)]).areas(r);
        self.hints(end, &[Palette, Help], true);
        if let Some((msg, _, err)) = &self.a.notice {
            self.line(
                base,
                format!(" {}", clip(msg, base.width.saturating_sub(1))).fg(if *err {
                    self.th.bad
                } else {
                    self.th.text
                }),
            );
            return;
        }
        let hints: &[Cmd] = if self.a.sidebar {
            &[Move, Enter, New, Rename, Remove, Menu, Focus, Quit]
        } else if m.active.is_none() {
            if m.task().is_some_and(Task::in_progress) {
                &[Enter, Pause, Stop, New, Menu, Quit]
            } else {
                &[Move, Enter, New, Open, Demo, Menu, Quit]
            }
        } else if m.task().is_some_and(|t| t.tab == Tab::Setup) {
            &[Enter, Open, Path, Demo, Overview, New, Quit]
        } else if m.task().is_some_and(Task::in_progress) {
            &[Pause, Stop, Enter, Overview, Menu, Quit]
        } else {
            &[Move, Enter, Overview, Menu, Open, New, Quit]
        };
        self.hints(base, hints, false)
    }
    pub(super) fn status(&self, t: &Task) -> (&'static str, Color) {
        if t.data.is_none() {
            return (self.sym("✎", "~"), self.th.dim);
        }
        if let Some(phase) = t.phase() {
            return match phase {
                Phase::Playing => (self.sym("●", "*"), self.th.ok),
                Phase::Paused => (self.sym("❚❚", "="), self.th.warn),
                Phase::Stopped => (self.sym("■", "#"), self.th.dim),
                Phase::Finished => (self.sym("✓", "v"), self.th.ok),
            };
        }
        match t.source {
            Source::File(_) => (self.sym("⇩", "<"), self.th.ok),
            _ => (self.sym("✓", "v"), self.th.ok),
        }
    }
    fn second(&self, t: &Task) -> Line<'static> {
        if let Some(p) = &t.playback {
            if let Some(s) = &t.data {
                let fill = (s.completed * 10 / s.total.max(1)) as usize;
                return Line::from(vec![
                    "   ".into(),
                    self.sym("━", "=").repeat(fill).fg(self.status(t).1),
                    self.sym("─", "-").repeat(10 - fill).fg(self.th.faint),
                    format!(
                        " {:>3}% {:>6}",
                        s.completed * 100 / s.total.max(1),
                        if p.phase == Phase::Playing {
                            format!("{}/s", p.rate())
                        } else {
                            time(p.elapsed())
                        }
                    )
                    .fg(self.th.dim),
                ]);
            }
        }
        if let Some(s) = &t.data {
            Line::from(
                format!(
                    "   {}  {} {}",
                    pct(s.completed, s.total, self.dash()),
                    self.t(m::MATCHED),
                    compact(s.matched, 6)
                )
                .fg(self.th.dim),
            )
        } else {
            Line::from(format!("   {}", self.t(m::NEED_FILE)).fg(self.th.warn))
        }
    }
    pub(super) fn sidebar(&mut self, area: Rect, strip: Rect) {
        let a = self.a;
        let m = &a.manager;
        if !strip.is_empty() {
            self.strip(strip);
            return;
        }
        let narrow = area.width == 4;
        let inner = if narrow {
            area
        } else {
            self.panel(area, self.t(m::TASKS), a.sidebar)
        };
        let [overview, body, new] = Layout::vertical([Length(1), Min(0), Length(1)]).areas(inner);
        let current = m.active.is_none();
        let text = if narrow {
            " 0".into()
        } else {
            format!(
                "{} {} {}",
                self.mark(current),
                self.sym("⌂", "0"),
                self.t(m::OVERVIEW)
            )
        };
        self.line(
            overview,
            Line::from(text).style(if current {
                self.th.selected()
            } else {
                Style::new()
            }),
        );
        self.bind(overview, Action::Jump(0));
        let h = if narrow { 1 } else { 2 };
        let range = window(m.current(), m.tasks.len(), body.height / h);
        let parts = Layout::vertical(std::iter::repeat_n(Length(h), range.len()).chain([Min(0)]))
            .split(body);
        for (i, r) in range.zip(parts.iter()) {
            let task = &m.tasks[i];
            let active = m.active == Some(task.id);
            let (icon, color) = self.status(task);
            let [title, detail] = Layout::vertical([Length(1), Min(0)]).areas(*r);
            let name = if narrow {
                format!("{}", (i + 1) % 10)
            } else {
                format!(" {}", clip(&task.label(a.lang), r.width.saturating_sub(4)))
            };
            let line = Line::from(vec![
                self.mark(active).fg(self.th.accent),
                icon.fg(color),
                Span::raw(name),
            ]);
            self.line(
                title,
                if active {
                    line.style(self.th.selected())
                } else {
                    line
                },
            );
            if !narrow {
                self.line(detail, self.second(task));
            }
            self.bind(*r, Action::Jump(i + 1));
        }
        self.scroll(body, m.tasks.len() * h as usize, m.current() * h as usize);
        if narrow {
            self.line(new, " +".fg(self.th.accent));
        } else {
            self.buttons(new, &[("+", m::NEW, Action::Run(Cmd::New))], false);
            self.line(new, Line::from("Ctrl+N ".fg(self.th.dim)).right_aligned());
        }
        self.bind(new, Action::Run(Cmd::New));
    }
    fn strip(&mut self, r: Rect) {
        let [start, items, plus] = Layout::horizontal([Length(12), Min(1), Length(4)]).areas(r);
        let m = &self.a.manager;
        self.line(
            start,
            format!(
                " {} {} ",
                self.mark(m.active.is_none()),
                self.t(m::OVERVIEW)
            )
            .fg(self.th.accent),
        );
        self.bind(start, Action::Jump(0));
        let count = (items.width / 15).max(1);
        let range = window(m.current(), m.tasks.len(), count);
        let slots = Layout::horizontal(std::iter::repeat_n(Fill(1), count as usize)).split(items);
        for (index, slot) in range.zip(slots.iter()) {
            let task = &m.tasks[index];
            let (icon, color) = self.status(task);
            let active = m.active == Some(task.id);
            let name = clip(&task.label(self.a.lang), slot.width.saturating_sub(4));
            let line = Line::from(vec![
                self.mark(active).fg(self.th.accent),
                icon.fg(color),
                Span::raw(format!(" {name}")),
            ]);
            self.line(
                *slot,
                if active {
                    line.style(self.th.selected())
                } else {
                    line
                },
            );
            self.bind(*slot, Action::Jump(index + 1));
        }
        self.line(plus, " + ".fg(self.th.accent));
        self.bind(plus, Action::Run(Cmd::New))
    }
    pub(super) fn overview(&mut self, area: Rect) {
        let m = &self.a.manager;
        let inside = self.panel(area, self.t(m::OVERVIEW), !self.a.sidebar);
        if m.tasks.is_empty() {
            self.line(inside, self.t(m::EMPTY).fg(self.th.dim));
            return;
        }
        let [table, detail] =
            Layout::vertical([Min(5), Length(if self.compact { 4 } else { 7 })]).areas(inside);
        let [_, body] = Layout::vertical([Length(1), Min(0)]).areas(table);
        let show_requests = table.width >= 70;
        let timing = table.width >= 88 && m.tasks.iter().any(|t| t.playback.is_some());
        let mut widths = vec![
            Length(2),
            Min(10),
            Length(10),
            Length(9),
            Length(9),
            Length(8),
        ];
        let mut labels = vec![
            "",
            self.t(m::NAME),
            self.t(m::STATUS),
            self.t(m::PROGRESS),
            self.t(m::MATCHED),
            self.t(m::ERRORS),
        ];
        if show_requests {
            widths.insert(4, Length(11));
            labels.insert(4, self.t(m::REQUESTS));
        }
        if timing {
            widths.insert(4, Length(9));
            widths.extend([Length(8), Length(7)]);
            labels.insert(4, self.t(m::RATE));
            labels.extend([self.t(m::ELAPSED), self.t(m::REMAIN)]);
        }
        let header = Row::new(labels.into_iter().enumerate().map(|(i, v)| {
            Cell::from(if i >= 3 {
                Line::from(v).right_aligned()
            } else {
                Line::from(v)
            })
        }))
        .style(Style::new().fg(self.th.dim));
        let range = window(m.row, m.tasks.len(), body.height);
        let targets = rows(body, range.len());
        let mut entries = vec![];
        for (i, &slot) in range.zip(targets.iter()) {
            let t = &m.tasks[i];
            let active = m.row == i;
            let (icon, color) = self.status(t);
            let mut values = vec![
                Cell::from(self.mark(active).fg(self.th.accent)),
                Cell::from(clean(&t.label(self.a.lang))),
                Cell::from(format!("{} {}", icon, self.t(t.status())).fg(color)),
            ];
            let s = t.data.as_ref();
            let mut stats = vec![
                s.map(|s| pct(s.completed, s.total, self.dash())),
                s.map(|s| compact(s.matched, 9)),
                s.map(|s| compact(s.errors, 8)),
            ];
            if show_requests {
                stats.insert(1, s.map(|s| compact(s.requests, 11)));
            }
            if timing {
                let p = t.playback.as_ref();
                stats.insert(
                    1,
                    p.filter(|p| p.phase == Phase::Playing)
                        .map(|p| format!("{}/s", p.rate())),
                );
                stats.push(p.map(|p| time(p.elapsed())));
                stats.push(
                    p.filter(|p| p.phase == Phase::Playing)
                        .map(|p| time(p.remaining())),
                );
            }
            values.extend(stats.into_iter().map(|v| {
                Cell::from(Line::from(v.unwrap_or_else(|| self.dash().to_owned())).right_aligned())
            }));
            let row = Row::new(values);
            entries.push(if active {
                row.style(self.th.selected())
            } else {
                row
            });
            self.bind(slot, Action::Select(i));
        }
        self.f
            .render_widget(Table::new(entries, widths).header(header), table);
        self.scroll(body, m.tasks.len(), m.row);
        if let Some(t) = m.task() {
            self.preview(detail, t);
        }
    }
    pub(super) fn task(&mut self, area: Rect) {
        let Some(t) = self.a.manager.task() else {
            return;
        };
        let name = clip(&t.label(self.a.lang), area.width.saturating_sub(20));
        let b = self.block(&name, !self.a.sidebar).title_top(
            Line::from(format!(" {} ", self.t(t.status())).fg(self.status(t).1)).right_aligned(),
        );
        let inside = b.inner(area);
        self.f.render_widget(b, area);
        let [tabs, body] = Layout::vertical([Length(1), Min(1)]).areas(inside);
        let cmds = [Cmd::Setup, Cmd::Results, Cmd::Errors, Cmd::Logs];
        let labels = cmds.map(|c| format!("{} {}", c.key(), self.t(c.spec().label)));
        let widths = labels.each_ref().map(|s| Length(s.width() as u16 + 3));
        let spots = Layout::horizontal(widths)
            .flex(ratatui::layout::Flex::Start)
            .split(tabs);
        let widget = Tabs::new(labels)
            .select(t.tab as usize)
            .divider(self.sym("│", "|").fg(self.th.faint))
            .style(Style::new().fg(self.th.dim))
            .highlight_style(Style::new().fg(self.th.accent).bold().underlined());
        self.f.render_widget(widget, tabs);
        for (&slot, cmd) in spots.iter().zip(cmds) {
            self.bind(slot, Action::Run(cmd));
        }
        match t.tab {
            Tab::Setup => self.setup(body, t),
            Tab::Results | Tab::Errors => self.metrics(body, t),
            Tab::Logs => self.logs(body, t),
        }
    }
}
