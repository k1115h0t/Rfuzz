use super::*;
use ratatui::widgets::Wrap;

fn guide(cmd: Cmd) -> (Label, Label) {
    use Cmd::*;
    match cmd {
        Open => (m::CHOOSE, m::TIP_OPEN),
        Path => (m::PASTE_HINT, m::TIP_PATH),
        Demo => (m::DEMO_HINT, m::TIP_DEMO),
        LoadSession => (m::LOAD_LINE, m::TIP_SESSION),
        Rename => (m::RENAME_HINT, m::TIP_NAME),
        Clone => (m::CLONE_LINE, m::TIP_CLONE),
        SaveSession => (m::SESSION_LINE, m::TIP_SAVE),
        Reload => (m::FILE_LINE, m::TIP_RELOAD),
        Results => (m::RESULTS_HINT, m::TIP_RESULTS),
        Export => (m::EXPORT_LINE, m::TIP_EXPORT),
        Compare => (m::COMPARE_LINE, m::TIP_COMPARE),
        PlaySample | Restart => (m::SAMPLE, m::TIP_PLAY),
        _ => (m::PALETTE_LINE, m::TIP_PALETTE),
    }
}

impl Ui<'_, '_> {
    pub(super) fn setup(&mut self, r: Rect, t: &Task) {
        let commands = self.a.setup_actions();
        let details = self.wide && r.height >= 14;
        let [list, _, side] = Layout::horizontal([
            Min(1),
            Length(u16::from(details)),
            Length(if details {
                (r.width / 3).clamp(32, 46)
            } else {
                0
            }),
        ])
        .areas(r);
        let show_tip = !details && list.height >= 10;
        let available = list.height.saturating_sub(if show_tip { 2 } else { 0 });
        let roomy = available >= 21;
        let grouped = available >= 13;
        let [intro, menu, tip] = Layout::vertical([
            Length(if grouped { 2 } else { 0 }),
            Min(1),
            Length(if show_tip { 2 } else { 0 }),
        ])
        .areas(list);
        if grouped {
            let title = if t.source == Source::Blank {
                m::START
            } else {
                m::PICK_TASK
            };
            self.line(
                intro,
                vec![
                    format!("  {}  ", self.t(title)).fg(self.th.text).bold(),
                    self.t(if t.source == Source::Blank {
                        m::TIP_PICK
                    } else {
                        m::TIP_CONFIG
                    })
                    .fg(self.th.dim),
                ],
            );
        }
        let groups = [(0, m::SOURCE), (4, m::TASK), (6, m::WORKSPACE)];
        let mut sizes = Vec::new();
        for i in 0..commands.len() {
            if grouped && groups.iter().any(|&(idx, _)| i == idx) {
                sizes.push(Length(1))
            }
            sizes.push(Length(if roomy { 2 } else { 1 }));
        }
        sizes.push(Min(0));
        let parts = Layout::vertical(sizes).split(menu);
        let mut parts = parts.iter().copied();
        for (i, cmd) in commands.into_iter().enumerate() {
            if grouped {
                if let Some(&(_, label)) = groups.iter().find(|&&(idx, _)| idx == i) {
                    let area = parts.next().unwrap();
                    let label = format!("  {} ", self.t(label));
                    let n = area
                        .width
                        .saturating_sub(Line::from(label.as_str()).width() as u16 + 2);
                    self.line(
                        area,
                        vec![
                            label.fg(self.th.dim),
                            self.sym("─", "-").repeat(n.into()).fg(self.th.faint),
                        ],
                    );
                    self.bind(area, Action::Select(i))
                }
            }
            let [row, _] = Layout::vertical([Length(1), Min(0)]).areas(parts.next().unwrap());
            let active = t.cursor() == i;
            let [key, title, desc] = Layout::horizontal([
                Length(10),
                Length(if self.a.lang == m::Lang::En { 24 } else { 20 }),
                Min(1),
            ])
            .areas(row);
            if active {
                self.f
                    .render_widget(Block::new().style(self.th.selected()), row);
            }
            self.line(
                key,
                vec![
                    self.mark(active).fg(self.th.accent),
                    format!(" {:<7}", cmd.key()).fg(self.th.accent),
                ],
            );
            let title_text = self.t(cmd.spec().label);
            if active {
                self.line(title, title_text.bold())
            } else {
                self.line(title, title_text)
            }
            let short = if cmd == Cmd::Rename {
                t.label(self.a.lang)
            } else {
                self.t(guide(cmd).0).to_owned()
            };
            self.line(
                desc,
                clip(&short, desc.width.saturating_sub(1)).fg(self.th.dim),
            );
            self.bind(row, Action::Run(cmd));
        }
        let selected = commands[t.cursor()];
        let hint = guide(selected).1;
        if show_tip {
            self.f.render_widget(
                Paragraph::new(self.t(hint))
                    .fg(self.th.dim)
                    .wrap(Wrap { trim: true }),
                Layout::horizontal([Length(2), Min(1), Length(2)]).split(tip)[1],
            );
        }
        if details {
            self.setup_context(side, t, selected, hint)
        }
    }
    fn setup_context(&mut self, area: Rect, task: &Task, cmd: Cmd, hint: Label) {
        let inside = self.panel(area, self.t(m::HOW_IT_WORKS), false);
        let [_, content, _] = Layout::horizontal([Length(1), Min(0), Length(1)]).areas(inside);
        let [_, action, _] = Layout::vertical([Length(1), Length(1), Min(0)]).areas(content);
        self.bind(action, Action::Run(cmd));
        let mut lines = vec![
            Line::from(""),
            Line::from(vec![
                format!("{}  ", cmd.key()).fg(self.th.accent),
                Span::raw(self.t(cmd.spec().label)),
            ]),
            Line::from(""),
            Line::from(self.t(hint).fg(self.th.dim)),
            Line::from(""),
        ];
        if task.source == Source::Blank {
            lines.push(Line::from(self.t(m::FORMAT_TYPES).bold()));
            for (ext, text) in [
                (".json", m::JSON_NOTE),
                (".jsonl", m::JSONL_NOTE),
                (".rfuzz-session", m::SESSION_TYPE),
            ] {
                lines.push(Line::from(vec![
                    format!("{ext}  ").fg(self.th.text),
                    self.t(text).fg(self.th.dim),
                ]));
            }
            lines.push(Line::from(""));
            lines.push(Line::from(self.t(m::FILE_NOTE).fg(self.th.dim)));
        } else {
            lines.push(Line::from(self.t(m::SOURCE).bold()));
            let name = match &task.source {
                Source::File(path) => clean(&path.to_string_lossy()),
                Source::Sample(i) => format!("{} {}", self.t(m::SAMPLE), ['A', 'B', 'C'][*i % 3]),
                Source::Blank => unreachable!(),
            };
            lines.push(Line::from(name.fg(self.th.dim)));
            if let Some(s) = &task.data {
                lines.push(Line::from(""));
                lines.push(Line::from(format!(
                    "{}   {} / {}",
                    self.t(m::DONE),
                    number(s.completed),
                    number(s.total)
                )));
                lines.push(Line::from(format!(
                    "{}   {}",
                    self.t(m::ERRORS),
                    number(s.errors)
                )));
            }
        }
        if content.height >= 17 {
            lines.push(Line::from(""));
            lines.push(Line::from(self.t(m::READ_ONLY).fg(self.th.dim)));
        }
        self.f
            .render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), content);
    }
}
