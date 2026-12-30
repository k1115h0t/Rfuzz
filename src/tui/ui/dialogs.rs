use super::super::picker::Picker;
use super::*;
use unicode_width::UnicodeWidthStr;

impl Ui<'_, '_> {
    fn edit(&mut self, r: Rect, prefix: &str, value: &str, cursor: usize) {
        let prefix = format!(" {prefix} ");
        let max = (r.width as usize).saturating_sub(prefix.width() + 1);
        let cursor = cursor.min(value.len());
        let mut start = 0;
        let mut width = value[..cursor].width();
        for (i, c) in value[..cursor].char_indices() {
            if width <= max {
                break;
            }
            width = width.saturating_sub(unicode_width::UnicodeWidthChar::width(c).unwrap_or(0));
            start = i + c.len_utf8();
        }
        let offset = (prefix.width() + width) as u16;
        self.line(
            r,
            vec![prefix.fg(self.th.accent), Span::raw(clean(&value[start..]))],
        );
        let [_, caret] = Layout::horizontal([Length(offset), Min(1)]).areas(r);
        self.f.set_cursor_position(caret.as_position())
    }
    pub(super) fn dialog(&mut self, area: Rect, d: &Dialog) {
        match d {
            Dialog::List(kind, editor, index) => {
                let entries = kind.items(&editor.value);
                let typing = *kind == ListKind::Palette;
                let h = if matches!(kind, ListKind::New | ListKind::Task) {
                    entries.len() as u16 + 5
                } else {
                    24
                };
                let inner = self.popup(area, kind.label(), 72, h);
                let [input, body, note, footer] = Layout::vertical([
                    Length(if typing { 2 } else { 0 }),
                    Min(1),
                    Length(1),
                    Length(1),
                ])
                .areas(inner);
                if typing {
                    self.edit(input, self.t(m::SEARCH), &editor.value, editor.cursor);
                }
                let range = window(*index, entries.len(), body.height);
                if entries.is_empty() {
                    self.line(body, self.t(m::NO_ACTIONS).fg(self.th.dim));
                }
                for (idx, &slot) in range.clone().zip(rows(body, range.len()).iter()) {
                    let cmd = entries[idx];
                    let spec = cmd.spec();
                    let selected = *index == idx;
                    let disabled = cmd.disabled(self.a).is_some();
                    let key = spec.keys.join(" / ");
                    let col = if disabled { self.th.dim } else { self.th.text };
                    let prefix = if matches!(kind, ListKind::Help | ListKind::Palette) {
                        let scope = self.t(spec.scope);
                        format!(
                            " {}{}",
                            scope,
                            " ".repeat(11usize.saturating_sub(scope.width()))
                        )
                    } else {
                        " ".to_owned()
                    };
                    let line = Line::from(vec![
                        self.mark(selected).fg(self.th.accent),
                        prefix.fg(self.th.dim),
                        self.t(spec.label).fg(col),
                    ]);
                    let [label, keys] =
                        Layout::horizontal([Min(1), Length(key.len() as u16 + 2)]).areas(slot);
                    if selected {
                        self.f
                            .render_widget(Block::new().style(self.th.selected()), slot);
                    }
                    self.line(label, line);
                    self.line(
                        keys,
                        Line::from(format!("{key} ").fg(if disabled {
                            self.th.dim
                        } else {
                            self.th.accent
                        }))
                        .right_aligned(),
                    );
                    self.bind(slot, Action::MenuRow(idx));
                }
                self.scroll(body, entries.len(), *index);
                if let Some(reason) = entries.get(*index).and_then(|c| c.disabled(self.a)) {
                    self.line(note, format!(" {}", self.t(reason)).fg(self.th.warn));
                }
                self.buttons(
                    footer,
                    &[
                        ("Enter", m::CONFIRM, Action::Accept),
                        ("Esc", m::BACK, Action::Dismiss),
                    ],
                    true,
                )
            }
            Dialog::Rename(editor) | Dialog::Limit(editor) => {
                let (title, caption) = if matches!(d, Dialog::Limit(_)) {
                    (m::LIMIT, m::LIMIT)
                } else {
                    (m::RENAME, m::NAME)
                };
                let body = self.popup(area, title, 66, 6);
                let [input, _, buttons] =
                    Layout::vertical([Length(1), Min(0), Length(1)]).areas(body);
                self.edit(input, self.t(caption), &editor.value, editor.cursor);
                self.buttons(
                    buttons,
                    &[
                        ("Enter", m::CONFIRM, Action::Accept),
                        ("Esc", m::CANCEL, Action::Dismiss),
                    ],
                    true,
                );
            }
            Dialog::Save(save) => {
                let box_area = self.popup(
                    area,
                    if save.overwrite {
                        m::OVERWRITE
                    } else if save.is_session() {
                        m::SAVE_SESSION
                    } else {
                        m::EXPORT
                    },
                    80,
                    10,
                );
                let [caption, dir, input, note, _, footer] = Layout::vertical([
                    Length(1),
                    Length(1),
                    Length(1),
                    Length(1),
                    Min(0),
                    Length(1),
                ])
                .areas(box_area);
                use super::super::state::export::SaveData;
                let text = match &save.data {
                    SaveData::Session(_) => format!(" {}", self.t(m::SESSION_HINT)),
                    SaveData::Totals(rows) => format!(
                        " {} {}  {}",
                        self.t(m::MARKED),
                        rows.len(),
                        self.t(m::FOR_EXPORT)
                    ),
                };
                self.line(caption, text.fg(self.th.dim));
                self.line(
                    dir,
                    format!(" {}", clean(&save.dir.to_string_lossy())).fg(self.th.dim),
                );
                if save.overwrite {
                    self.line(
                        input,
                        format!(" {}", clean(&save.input.value)).fg(self.th.warn),
                    );
                    self.choices(footer, save.choice, m::CONFIRM)
                } else {
                    self.edit(
                        input,
                        self.t(m::FILE_PATH),
                        &save.input.value,
                        save.input.cursor,
                    );
                    self.line(
                        note,
                        format!(
                            " {}",
                            self.t(if save.is_session() {
                                m::SESSION_EXT
                            } else {
                                m::EXPORT_HINT
                            })
                        )
                        .fg(self.th.dim),
                    );
                    let buttons = [
                        ("Tab", m::FORMAT_SWITCH, Action::Swap),
                        ("Enter", m::CONFIRM, Action::Accept),
                        ("Esc", m::BACK, Action::Dismiss),
                    ];
                    self.buttons(footer, &buttons[usize::from(save.is_session())..], true)
                }
            }
            Dialog::Compare(c) => self.compare(area, c),
            Dialog::Baseline(_, ids, index) => {
                let inside = self.popup(area, m::BASELINE, 70, ids.len().min(15) as u16 + 4);
                let range = window(*index, ids.len(), inside.height);
                for (i, &slot) in range.clone().zip(rows(inside, range.len()).iter()) {
                    let t = &self.a.manager.tasks[self.a.manager.index(ids[i]).unwrap()];
                    let line = Line::from(format!(
                        "{} {}",
                        self.mark(*index == i),
                        clean(&t.label(self.a.lang))
                    ));
                    self.line(
                        slot,
                        if *index == i {
                            line.style(self.th.selected())
                        } else {
                            line
                        },
                    );
                    self.bind(slot, Action::MenuRow(i))
                }
            }
            Dialog::Detail => {
                let body = self.popup(area, m::DETAIL, 62, 14);
                if let Some(t) = self.a.manager.task() {
                    self.detail(body, t)
                }
            }
            Dialog::Confirm(command, selection) => {
                let quit = *command == Cmd::Quit;
                let body = self.popup(
                    area,
                    if quit {
                        m::QUIT_TITLE
                    } else {
                        command.spec().label
                    },
                    66,
                    12,
                );
                let [info, names, session, footer] =
                    Layout::vertical([Length(2), Min(0), Length(u16::from(quit)), Length(1)])
                        .areas(body);
                self.line(
                    info,
                    format!(
                        " {}",
                        self.t(if quit {
                            if self.a.manager.tasks.iter().any(Task::in_progress) {
                                m::DEMO_EXIT
                            } else {
                                m::QUIT_HINT
                            }
                        } else if *command == Cmd::Stop {
                            m::STOP_HINT
                        } else {
                            m::KEEP_FILES
                        })
                    )
                    .fg(self.th.warn),
                );
                let mut items = vec![];
                for t in &self.a.manager.tasks {
                    if (quit && (t.dirty || t.in_progress()))
                        || (!quit && self.a.manager.in_selection(t.id))
                    {
                        items.push(Line::from(format!("  {}", clean(&t.label(self.a.lang)))));
                    }
                }
                if items.len() > names.height as usize && names.height > 0 {
                    let remaining = items.len() + 1 - names.height as usize;
                    items.truncate(names.height as usize - 1);
                    items.push(Line::from(format!("  +{remaining}").fg(self.th.dim)));
                }
                self.f.render_widget(Paragraph::new(items), names);
                if quit {
                    self.buttons(
                        session,
                        &[("Ctrl+S", m::SAVE_EXIT, Action::Run(Cmd::SaveSession))],
                        false,
                    );
                }
                self.choices(footer, *selection, command.spec().label);
            }
        }
    }
    fn choices(&mut self, footer: Rect, selection: usize, confirm: Label) {
        let buttons = Layout::horizontal([Fill(1), Fill(1)]).split(footer);
        for (i, l) in [m::CANCEL, confirm].into_iter().enumerate() {
            let line = Line::from(format!(" {} {}", self.mark(i == selection), self.t(l)));
            self.line(
                buttons[i],
                if i == selection {
                    line.style(self.th.selected())
                } else {
                    line
                },
            );
            self.bind(buttons[i], Action::Choice(i));
        }
    }
    pub(super) fn picker(&mut self, area: Rect, p: &Picker) {
        let inside = self.popup(
            area,
            if p.session {
                m::RESTORE_SESSION
            } else if self.a.pending_baseline.is_some() {
                m::BASELINE
            } else {
                m::OPEN
            },
            80,
            24,
        );
        let [dir, input, body, preview, footer] =
            Layout::vertical([Length(1), Length(1), Min(0), Length(2), Length(1)]).areas(inside);
        self.line(
            dir,
            format!(
                " {}  {}",
                self.t(m::FOLDER),
                clean(&p.dir.to_string_lossy())
            )
            .fg(self.th.dim),
        );
        if let Some(value) = &p.input {
            self.edit(input, self.t(m::SHORT_PATH), value, p.cursor);
        } else if let Some(value) = &p.filter {
            self.edit(input, "/", value, p.cursor);
        } else {
            self.line(
                input,
                format!(
                    " {}   {}",
                    self.t(m::SHORT_PATH),
                    self.t(if p.session {
                        m::SESSION_CHOOSE
                    } else {
                        m::CHOOSE
                    })
                )
                .fg(self.th.dim),
            )
        }
        if !p.typing() {
            self.bind(input, Action::TypePath);
        }
        let range = window(p.selected, p.len(), body.height);
        if range.is_empty() && p.input.is_none() {
            self.line(body, self.t(m::NO_FILES).fg(self.th.warn));
        }
        for (i, &slot) in range.clone().zip(rows(body, range.len()).iter()) {
            let Some(entry) = p.entry(i) else { continue };
            let active = i == p.selected && p.input.is_none();
            let label = entry.path.file_name().unwrap_or_default().to_string_lossy();
            let line = Line::from(vec![
                self.mark(active).fg(self.th.accent),
                format!(" {}{}", clean(&label), if entry.is_dir { "/" } else { "" }).fg(
                    if entry.is_dir {
                        self.th.info
                    } else {
                        self.th.text
                    },
                ),
            ]);
            self.line(
                slot,
                if active {
                    line.style(self.th.selected())
                } else {
                    line
                },
            );
            self.bind(slot, Action::File(i));
        }
        self.scroll(body, p.len(), p.selected);
        let [one, two] = Layout::vertical([Length(1), Length(1)]).areas(preview);
        if p.truncated {
            self.line(one, self.t(m::TOO_MANY).fg(self.th.warn));
        }
        if p.input.is_some() {
            self.line(two, self.t(m::PASTE_HINT).fg(self.th.dim));
        } else if p.session {
            self.line(two, self.t(m::OPEN_DRAFTS).fg(self.th.dim));
        } else {
            match &p.preview {
                Some(Ok(s)) => self.line(
                    two,
                    format!(
                        " {}   {} {}   {} {}",
                        self.t(m::PREVIEW),
                        self.t(m::DONE),
                        number(s.completed),
                        self.t(m::ERRORS),
                        number(s.errors)
                    )
                    .fg(self.th.info),
                ),
                Some(Err(e)) => self.line(two, e.message(self.a.lang).fg(self.th.bad)),
                None => {}
            }
        }
        self.buttons(
            footer,
            &[
                ("Enter", m::ENTER, Action::Accept),
                ("Esc", m::BACK, Action::Dismiss),
                ("/", m::FILTER, Action::Filter),
                ("p", m::SHORT_PATH, Action::TypePath),
                ("<", m::PARENT, Action::Parent),
            ],
            false,
        );
    }
}
