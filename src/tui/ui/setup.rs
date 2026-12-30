use super::super::state::form::{FormGroup, TaskForm};
use super::*;
use crate::engine::run_api::PlanHosts;
use ratatui::widgets::Wrap;

impl Ui<'_, '_> {
    pub(super) fn setup(&mut self, r: Rect, t: &Task) {
        let [body, cmd_bar] = Layout::vertical([Min(4), Length(1)]).areas(r);
        let show_preview = self.wide && body.width >= 88;
        let show_groups = body.width >= 60;
        let [groups_area, fields_area, preview_area] = Layout::horizontal([
            Length(if show_groups { 18 } else { 0 }),
            Min(24),
            Length(if show_preview {
                (body.width / 3).clamp(32, 46)
            } else {
                0
            }),
        ])
        .areas(body);

        // 1. Groups panel (left)
        if !groups_area.is_empty() {
            let focus = !self.a.sidebar && t.form_pane == 0;
            let inner = self.panel(groups_area, self.t(m::GROUPS), focus);
            let slots = rows(inner, FormGroup::ALL.len());
            for (i, (&grp, &slot)) in FormGroup::ALL.iter().zip(slots.iter()).enumerate() {
                let active = t.form_group == i;
                let lbl = if self.a.lang == m::Lang::Zh {
                    grp.label().0
                } else {
                    grp.label().1
                };
                if active {
                    self.f
                        .render_widget(Block::new().style(self.th.selected()), slot);
                }
                self.line(
                    slot,
                    vec![
                        self.mark(active).fg(self.th.accent),
                        Span::raw(format!(" {lbl}")).fg(if active {
                            self.th.text
                        } else {
                            self.th.dim
                        }),
                    ],
                );
            }
        }

        // 2. Fields panel (center)
        {
            let focus = !self.a.sidebar && t.form_pane == 1;
            let grp = t.current_group();
            let gtitle = if self.a.lang == m::Lang::Zh {
                grp.label().0
            } else {
                grp.label().1
            };
            let inner = self.panel(fields_area, gtitle, focus);
            let [banner, list, hint_row] = Layout::vertical([
                Length(u16::from(t.is_frozen())),
                Min(1),
                Length(1),
            ])
            .areas(inner);
            if !banner.is_empty() {
                self.line(
                    banner,
                    format!(" {}", self.t(m::FROZEN_NOTE)).fg(self.th.warn),
                );
            }
            let fields = TaskForm::fields_in(grp);
            let cursor = t.cursor().min(fields.len().saturating_sub(1));
            let range = window(cursor, fields.len(), list.height);
            let slots = rows(list, range.len());
            for (idx, &slot) in range.clone().zip(slots.iter()) {
                let fdef = fields[idx];
                let active = focus && cursor == idx;
                let name = if self.a.lang == m::Lang::Zh {
                    fdef.label.0
                } else {
                    fdef.label.1
                };
                let val = t.form.get_display(fdef.id);
                let val_disp = if val.is_empty() {
                    self.dash().to_string()
                } else {
                    val
                };
                if active {
                    self.f
                        .render_widget(Block::new().style(self.th.selected()), slot);
                }
                let [left, right] = Layout::horizontal([Length(26), Min(6)]).areas(slot);
                self.line(
                    left,
                    vec![
                        self.mark(active).fg(self.th.accent),
                        Span::raw(format!(" {}", clip(name, left.width.saturating_sub(2)))).fg(
                            if active {
                                self.th.text
                            } else {
                                self.th.dim
                            },
                        ),
                    ],
                );
                self.line(
                    right,
                    clip(&val_disp, right.width.saturating_sub(1)).fg(if val_disp == self.dash() {
                        self.th.faint
                    } else if t.is_frozen() {
                        self.th.dim
                    } else {
                        self.th.text
                    }),
                );
                self.bind(slot, Action::Select(idx));
            }
            self.scroll(list, fields.len(), cursor);
            if let Some(fdef) = fields.get(cursor) {
                let hint = if self.a.lang == m::Lang::Zh {
                    fdef.hint.0
                } else {
                    fdef.hint.1
                };
                self.line(hint_row, format!(" {hint}").fg(self.th.dim));
            }
        }

        // 3. Live Plan Preview panel (right)
        if !preview_area.is_empty() {
            let inner = self.panel(preview_area, self.t(m::PLAN_PREVIEW), false);
            let mut lines = Vec::new();
            let active_plan = t
                .live
                .as_ref()
                .and_then(|l| l.plan.as_ref())
                .map(Ok)
                .or_else(|| t.plan.as_ref().map(|r| r.as_ref()));
            match active_plan {
                Some(Ok(plan)) => {
                    lines.push(Line::from(vec![
                        format!("{}  ", self.t(m::EST_REQUESTS)).fg(self.th.dim),
                        number(plan.total as u64).fg(self.th.text).bold(),
                    ]));
                    lines.push(Line::from(vec![
                        format!("{} ", self.t(m::MODE_SCHED)).fg(self.th.dim),
                        format!("{} / {}", plan.mode, plan.schedule).fg(self.th.text),
                    ]));
                    let host_s = match &plan.hosts {
                        PlanHosts::Fixed(h) => h.join(", "),
                        PlanHosts::Dynamic { keyword, count, .. } => {
                            format!("{keyword} ({count})")
                        }
                        PlanHosts::Unknown => self.dash().to_string(),
                    };
                    lines.push(Line::from(vec![
                        format!("{}  ", self.t(m::TARGET_HOSTS)).fg(self.th.dim),
                        host_s.fg(self.th.info),
                    ]));
                    if !plan.wordlists.is_empty() {
                        lines.push(Line::from(""));
                        for wl in &plan.wordlists {
                            lines.push(Line::from(vec![
                                format!("{} {} ", self.sym("✓", "v"), wl.keyword).fg(self.th.ok),
                                format!("{} ({})", number(wl.count as u64), wl.source)
                                    .fg(self.th.dim),
                            ]));
                        }
                    }
                    for w in &plan.warnings {
                        lines.push(Line::from(format!("! {w}").fg(self.th.warn)));
                    }
                    if let Some(req) = &plan.first_request {
                        lines.push(Line::from(""));
                        lines.push(Line::from(self.t(m::FIRST_REQ).fg(self.th.dim)));
                        for l in req.lines().take(6) {
                            lines.push(Line::from(format!("  {}", clean(l)).fg(self.th.text)));
                        }
                    }
                }
                Some(Err(err)) => {
                    lines.push(Line::from(self.t(m::NOT_READY).fg(self.th.warn).bold()));
                    lines.push(Line::from(""));
                    lines.push(Line::from(clean(err).fg(self.th.bad)));
                }
                None => {
                    lines.push(Line::from(self.t(m::START).bold()));
                    lines.push(Line::from(""));
                    lines.push(Line::from(
                        format!("F7  {}", self.t(m::TEMPLATE_DIR)).fg(self.th.accent),
                    ));
                    lines.push(Line::from(
                        format!("F9  {}", self.t(m::TEMPLATE_PARAM)).fg(self.th.accent),
                    ));
                    lines.push(Line::from(
                        format!("i   {}", self.t(m::IMPORT_CMD)).fg(self.th.accent),
                    ));
                    lines.push(Line::from(
                        format!("o   {}", self.t(m::OPEN)).fg(self.th.accent),
                    ));
                    lines.push(Line::from(
                        format!("D   {}", self.t(m::DEMO)).fg(self.th.accent),
                    ));
                    lines.push(Line::from(""));
                    lines.push(Line::from(self.t(m::SETUP_HINT).fg(self.th.dim)));
                }
            }
            self.f
                .render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
        }

        // 4. Bottom live CLI command preview bar
        let cmd_text = if t.form.is_empty() {
            " rfuzz ...".to_string()
        } else {
            format!(" {}", t.form.command_line())
        };
        let [cmd_slot, copy_slot] = Layout::horizontal([Min(10), Length(14)]).areas(cmd_bar);
        self.line(
            cmd_slot,
            clip(&cmd_text, cmd_slot.width).fg(self.th.dim),
        );
        self.buttons(copy_slot, &[("y", m::COPY_CMD, Action::Run(Cmd::CopyCmd))], true);
    }
}
