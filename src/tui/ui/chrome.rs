use super::*;
use ratatui::widgets::Tabs;
use unicode_width::UnicodeWidthStr;

impl Ui<'_, '_> {
    pub(super) fn header(&mut self, area: Rect) {
        let m = &self.a.manager;
        let right = if area.width >= 100 {
            49
        } else if self.a.lang == m::Lang::En {
            22
        } else {
            18
        };
        let [stats, actions] = Layout::horizontal([Min(1), Length(right)]).areas(area);
        let mut spans = vec![
            " rfuzz  ".fg(self.th.text).bold(),
            self.t(m::LIVE_MODE).fg(self.th.dim),
            format!("   {} {}", self.t(m::TASKS), m.tasks.len()).fg(self.th.text),
        ];
        let playing = m
            .tasks
            .iter()
            .filter(|t| t.phase() == Some(Phase::Playing) || t.is_live_active() && t.queued_config.is_none())
            .count();
        let queued = m
            .tasks
            .iter()
            .filter(|t| t.phase() == Some(Phase::Waiting) || t.queued_config.is_some())
            .count();
        if playing > 0 || queued > 0 {
            if stats.width < 48 {
                spans.push(format!("  {} {playing}", self.sym("●", "*")).fg(self.th.ok));
                if queued > 0 {
                    spans.push(format!("  {} {queued}", self.sym("◌", "o")).fg(self.th.warn));
                }
            } else {
                spans.push(format!("  {} {playing}", self.t(m::RUNNING)).fg(self.th.ok));
                if queued > 0 {
                    spans.push(format!("  {} {queued}", self.t(m::WAITING)).fg(self.th.warn));
                }
            }
            if stats.width >= 70 {
                let demo_rate: u64 = m
                    .tasks
                    .iter()
                    .filter_map(|t| t.playback.as_ref())
                    .map(|p| p.rate())
                    .sum();
                let live_rate: u64 = m
                    .tasks
                    .iter()
                    .filter_map(|t| t.live.as_ref())
                    .filter(|l| l.is_active())
                    .map(|l| l.progress.live_metrics(1).recent_rates.last().copied().unwrap_or(0))
                    .sum();
                spans.push(
                    format!("    {} {}/s", self.t(m::SUMMARY_RATE), demo_rate + live_rate)
                        .fg(self.th.dim),
                );
                if let Some((used, soft)) = m.total_fd_estimate() {
                    let fd_col = if used * 5 >= soft * 4 {
                        self.th.warn
                    } else {
                        self.th.dim
                    };
                    spans.push(format!("   FD {used}/{soft}").fg(fd_col));
                }
            }
        } else if !self.compact {
            let drafts = m
                .tasks
                .iter()
                .filter(|t| t.data.is_none() && t.live.is_none())
                .count();
            if drafts > 0 {
                spans.push(format!("  {} {drafts}", self.t(m::DRAFT)).fg(self.th.dim));
            }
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
        if self.a.dialog.is_some() || self.a.picker.is_some() {
            self.f.render_widget(Clear, r);
            if let Some((msg, _, err)) = &self.a.notice {
                self.line(
                    r,
                    format!(" {}", clip(msg, r.width.saturating_sub(1))).fg(if *err {
                        self.th.bad
                    } else {
                        self.th.text
                    }),
                );
            } else {
                let caption = if self.a.typing() {
                    m::EDIT_TIP
                } else if matches!(self.a.dialog, Some(Dialog::Confirm(..)))
                    || matches!(&self.a.dialog,Some(Dialog::Save(s)) if s.overwrite)
                {
                    m::CONFIRM_TIP
                } else if matches!(&self.a.dialog, Some(Dialog::Compare(_))) {
                    m::COMPARE_TIP
                } else {
                    m::MENU_TIP
                };
                self.line(r, format!(" {}", self.t(caption)).fg(self.th.dim))
            }
            return;
        }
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
                &[Enter, Mark, Compare, Pause, Stop, New, SortNext, Menu, Quit]
            } else {
                &[
                    Move, Enter, Mark, Compare, Export, New, Open, SortNext, Demo, Menu, Quit,
                ]
            }
        } else if m.task().is_some_and(|t| t.tab == Tab::Setup) {
            &[Enter, PlaySample, DryRun, ImportCmd, CopyCmd, Overview, New, Quit]
        } else if m.task().is_some_and(|t| t.live.is_some() && t.tab == Tab::Results) {
            &[Pause, Stop, FilterHits, GroupHits, HideSimilar, CopyCurl, Export, Quit]
        } else if m.task().is_some_and(|t| t.in_progress() || t.is_live_active()) {
            &[Pause, Stop, Enter, Overview, Compare, Export, Menu, Quit]
        } else if m
            .task()
            .is_some_and(|t| matches!(t.source, Source::File(_)) && t.data.is_some())
        {
            &[Enter, Compare, Export, Overview, Reload, Open, Menu, Quit]
        } else {
            &[
                Move, Enter, Overview, Compare, Export, Menu, Open, New, Quit,
            ]
        };
        self.hints(base, hints, false)
    }
    pub(super) fn status(&self, t: &Task) -> (&'static str, Color) {
        if t.queued_config.is_some() {
            return (self.sym("◌", "o"), self.th.warn);
        }
        if let Some(live) = &t.live {
            if live.read_only {
                return (self.sym("⇩", "<"), self.th.ok);
            }
            if live.is_active() && live.control.is_paused() {
                return (self.sym("❚❚", "="), self.th.warn);
            }
            return match &live.phase {
                crate::engine::run_api::RunPhase::LoadingWordlists
                | crate::engine::run_api::RunPhase::Prechecking => {
                    (self.sym("●", "*"), self.th.dim)
                }
                crate::engine::run_api::RunPhase::Running => (self.sym("●", "*"), self.th.ok),
                crate::engine::run_api::RunPhase::Stopping => (self.sym("■", "#"), self.th.warn),
                crate::engine::run_api::RunPhase::Finished => {
                    if live.summary.as_ref().is_some_and(|s| s.stopped_by_user) {
                        (self.sym("■", "#"), self.th.dim)
                    } else {
                        (self.sym("✓", "v"), self.th.ok)
                    }
                }
                crate::engine::run_api::RunPhase::Failed(_) => (self.sym("✗", "x"), self.th.bad),
            };
        }
        if t.data.is_none() {
            return (self.sym("✎", "~"), self.th.dim);
        }
        if let Some(phase) = t.phase() {
            return match phase {
                Phase::Waiting => (self.sym("◌", "o"), self.th.warn),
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
        if t.phase() == Some(Phase::Waiting) {
            let pos = self
                .a
                .manager
                .tasks
                .iter()
                .filter(|x| x.phase() == Some(Phase::Waiting))
                .position(|x| x.id == t.id)
                .unwrap_or(0)
                + 1;
            return Line::from(format!("   {} #{pos}", self.t(m::WAITING)).fg(self.th.warn));
        }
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
            let hint = match t.source {
                Source::Blank => m::NEED_FILE,
                Source::Sample(_) => m::READY_SAMPLE,
                Source::File(_) | Source::Jsonl(_) => m::READY_FILE,
                Source::Live => m::RUN_TASK,
            };
            Line::from(format!("   {}", self.t(hint)).fg(self.th.dim))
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
            let badge = if task.unread > 0 {
                format!(" +{} ", task.unread)
            } else {
                String::new()
            };
            let name = if narrow {
                if i < 99 {
                    format!("{}", i + 1)
                } else {
                    self.sym("…", ".").into()
                }
            } else {
                format!(
                    " {}",
                    clip(
                        &task.label(a.lang),
                        r.width.saturating_sub(4 + badge.width() as u16)
                    )
                )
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
                if task.unread > 0 {
                    self.line(title, Line::from(badge.fg(self.th.info)).right_aligned())
                }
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
        let arrows = u16::from(range.len() < m.tasks.len()) * 2;
        let [prev, items, next] =
            Layout::horizontal([Length(arrows), Min(1), Length(arrows)]).areas(items);
        if arrows > 0 {
            self.line(prev, self.sym("‹ ", "[ ").fg(self.th.accent));
            self.line(next, self.sym(" ›", " ]").fg(self.th.accent));
            self.bind(prev, Action::Run(Cmd::Previous));
            self.bind(next, Action::Run(Cmd::Next));
        }
        let slots = Layout::horizontal(std::iter::repeat_n(Fill(1), count as usize)).split(items);
        for (index, slot) in range.zip(slots.iter()) {
            let task = &m.tasks[index];
            let (icon, color) = self.status(task);
            let active = m.active == Some(task.id);
            let suffix = if task.unread > 0 {
                format!(" +{}", task.unread)
            } else if let Some(s) = &task.data {
                if s.total > 0 && s.completed <= s.total {
                    format!(" {}%", u128::from(s.completed) * 100 / u128::from(s.total))
                } else {
                    String::new()
                }
            } else {
                String::new()
            };
            let prefix = format!("{}{} ", self.mark(active), icon);
            let available = slot.width.saturating_sub(prefix.width() as u16 + 1);
            let name = clip(
                &task.label(self.a.lang),
                available.saturating_sub(suffix.width() as u16),
            );
            let line = Line::from(vec![
                self.mark(active).fg(self.th.accent),
                icon.fg(color),
                Span::raw(format!(" {name}")),
                suffix.fg(if task.unread > 0 {
                    self.th.info
                } else {
                    self.th.dim
                }),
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
