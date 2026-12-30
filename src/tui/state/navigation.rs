use super::super::{
    action::{Action, Cmd},
    i18n as m, keymap,
    picker::{Picker, MAX_INPUT},
    report::check_path,
    ui::Targets,
};
use super::{
    app::App,
    dialog::{Dialog, ListKind},
};
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use std::{fs, time::Duration};

impl App {
    pub fn typing(&self) -> bool {
        matches!(&self.dialog,Some(Dialog::Save(s)) if !s.overwrite)
            || matches!(
                self.dialog,
                Some(
                    Dialog::Rename(_)
                        | Dialog::Limit(_)
                        | Dialog::ImportCmd(_)
                        | Dialog::Filter(_)
                        | Dialog::EditField { .. }
                        | Dialog::List(ListKind::Palette, ..)
                )
            )
            || self.picker.as_ref().is_some_and(Picker::typing)
    }
    pub fn key(&mut self, k: KeyEvent) {
        use KeyCode::*;
        if k.kind == KeyEventKind::Release
            || k.kind == KeyEventKind::Repeat
                && !matches!(
                    k.code,
                    Up | Down | Left | Right | PageUp | PageDown | Backspace
                )
                && !(self.typing() && matches!(k.code, Char(_) | Delete))
        {
            return;
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && matches!(k.code, Char('c' | 'C')) {
            if self
                .last_interrupt
                .is_some_and(|t| self.now.saturating_duration_since(t) < Duration::from_secs(1))
            {
                self.quit = true;
            } else {
                self.last_interrupt = Some(self.now);
                if self.typing() || self.picker.is_some() {
                    self.back()
                } else {
                    self.command(Cmd::Quit)
                }
            }
            return;
        }
        if matches!(self.dialog, Some(Dialog::Confirm(Cmd::Quit, _)))
            && ctrl
            && matches!(k.code, Char('s' | 'S'))
        {
            self.dispatch(Action::Run(Cmd::SaveSession));
            return;
        }
        if self.dialog.is_some() || self.picker.is_some() {
            if k.code == Esc {
                self.dispatch(Action::Dismiss);
                return;
            }
            if k.code == Enter {
                self.dispatch(Action::Accept);
                return;
            }
            if let Some(n) = keymap::navigation(k, self.typing()) {
                self.dispatch(Action::Move(n));
                return;
            }
            self.notice = None;
            if matches!(&self.dialog,Some(Dialog::Save(s)) if !s.overwrite) && k.code == Tab {
                self.dispatch(Action::Swap);
                return;
            }
            if let Some(input) = self.editing() {
                if !input.key(k) {
                    self.fail(m::BAD_INPUT)
                }
                return;
            }
            if matches!(self.dialog, Some(Dialog::Compare(_)))
                && matches!(k.code, Char('s' | 'S') | Tab)
            {
                self.dispatch(Action::Swap);
                return;
            }
            if let Some(Dialog::List(kind, ..)) = &self.dialog {
                if let Some(Action::Run(cmd)) = keymap::translate(k) {
                    if !matches!(
                        cmd,
                        Cmd::Enter | Cmd::Back | Cmd::Focus | Cmd::Help | Cmd::Move
                    ) && kind.items("").contains(&cmd)
                    {
                        if let Some(reason) = cmd.disabled(self) {
                            self.fail(reason)
                        } else {
                            self.dialog = None;
                            self.command(cmd);
                        }
                        return;
                    }
                }
            }
            if let Some(d) = &self.dialog {
                match k.code {
                    Char('y' | 'Y')
                        if matches!(
                            d,
                            Dialog::Confirm(..)
                                | Dialog::LaunchConfirm { .. }
                                | Dialog::ReplayConfirm { .. }
                        ) =>
                    {
                        self.dispatch(Action::Choice(1))
                    }
                    Char('n' | 'N')
                        if matches!(
                            d,
                            Dialog::Confirm(..)
                                | Dialog::LaunchConfirm { .. }
                                | Dialog::ReplayConfirm { .. }
                        ) =>
                    {
                        self.dispatch(Action::Dismiss)
                    }
                    F(6) if matches!(d, Dialog::LaunchConfirm { .. }) => {
                        self.dialog = None;
                        self.run_dry_run();
                    }
                    Char('?') | F(1) if matches!(d, Dialog::List(ListKind::Help, ..)) => {
                        self.dispatch(Action::Dismiss)
                    }
                    Left | BackTab => self.dispatch(Action::Move(-1)),
                    Right | Tab => self.dispatch(Action::Move(1)),
                    _ => {}
                }
                return;
            }
            if let Some(p) = self.picker.as_mut() {
                if p.typing() {
                    match k.code {
                        Char('u' | 'U') if ctrl => p.edit(k.code),
                        Char(c) if !ctrl => {
                            if !p.type_text(&c.to_string()) {
                                self.fail(m::BAD_INPUT)
                            }
                        }
                        Left | Right | Backspace | Delete | Home | End => p.edit(k.code),
                        _ => {}
                    }
                } else {
                    match k.code {
                        Char('p' | 'P') => self.dispatch(Action::TypePath),
                        Char('/') => self.dispatch(Action::Filter),
                        Left | Backspace => self.dispatch(Action::Parent),
                        Right => self.dispatch(Action::Accept),
                        _ => {}
                    }
                }
            }
            return;
        }
        if matches!(k.code, Left | Right) {
            if self.sidebar {
                if k.code == Right {
                    self.sidebar = false;
                }
                return;
            }
            if self.manager.active.is_some() {
                if let Some(t) = self.manager.task_mut() {
                    if t.tab == super::task::Tab::Setup {
                        t.form_pane = if k.code == Left { 0 } else { 1 };
                        return;
                    }
                    if t.tab == super::task::Tab::Results {
                        if let Some(live) = t.live.as_mut() {
                            live.detail_tab =
                                (live.detail_tab + if k.code == Left { 2 } else { 1 }) % 3;
                            live.detail_scroll = 0;
                            return;
                        }
                    }
                    let i = (t.tab as usize + if k.code == Left { 3 } else { 1 }) % 4;
                    self.tab(super::task::Tab::ALL[i]);
                }
            }
        } else if let Some(act) = keymap::translate(k) {
            self.dispatch(act)
        }
    }
    pub fn paste(&mut self, text: &str) {
        let clean = text.trim_end_matches(['\n', '\r']);
        if clean.is_empty() {
            return;
        }
        if clean.chars().any(char::is_control) || clean.len() > MAX_INPUT {
            self.fail(m::BAD_INPUT);
            return;
        }
        if let Some(input) = self.editing() {
            if !input.insert(clean) {
                self.fail(m::BAD_INPUT)
            }
        } else if self.dialog.is_none() {
            if self.picker.is_none() {
                self.browse(true)
            }
            if let Some(p) = &mut self.picker {
                if !p.typing() {
                    p.input = Some(String::new());
                    p.cursor = 0
                }
                if !p.type_text(clean) {
                    self.fail(m::BAD_INPUT)
                }
            }
        }
    }
    pub fn mouse(&mut self, ev: MouseEvent, targets: &Targets) {
        let hit = targets.hit(ev.column, ev.row);
        match ev.kind {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                if self.dialog.is_none() && self.picker.is_none() {
                    self.sidebar = matches!(hit, Some(Action::Jump(_)))
                }
                self.dispatch(Action::Move(if ev.kind == MouseEventKind::ScrollUp {
                    -1
                } else {
                    1
                }));
            }
            MouseEventKind::Down(MouseButton::Right)
                if self.dialog.is_none() && self.picker.is_none() =>
            {
                if let Some(act @ (Action::Jump(_) | Action::Select(_))) = hit {
                    self.dispatch(act);
                    self.command(Cmd::Menu);
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let Some(action) = hit else { return };
                let double = self.last_click.is_some_and(|(when, old)| {
                    old == action
                        && self.now.saturating_duration_since(when) < Duration::from_millis(410)
                });
                self.last_click = (!double).then_some((self.now, action));
                self.dispatch(action);
                if double {
                    match action {
                        Action::File(_) => self.dispatch(Action::Accept),
                        Action::Select(_) => self.dispatch(if self.dialog.is_some() {
                            Action::Accept
                        } else {
                            Action::Run(Cmd::Enter)
                        }),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    pub fn browse(&mut self, direct: bool) {
        self.start_picker(direct, false)
    }
    pub fn browse_session(&mut self) {
        self.start_picker(false, true)
    }
    fn start_picker(&mut self, direct: bool, session: bool) {
        self.pending_baseline = None;
        let mut p = Picker::new(self.dir.clone());
        p.session = session;
        if direct {
            p.input = Some(String::new());
            p.direct = true;
        } else if let Err(e) = p.visit(&self.dir) {
            self.notify(e.message(self.lang), true);
        }
        self.picker = Some(p)
    }
    pub fn picker_action(&mut self, action: Action) {
        let Some(p) = self.picker.as_mut() else {
            return;
        };
        match action {
            Action::Dismiss if p.filter.is_some() => p.set_filter(None),
            Action::Dismiss if p.input.is_some() && !p.direct => {
                p.input = None;
                p.cursor = 0;
            }
            Action::Dismiss => {
                self.picker = None;
                self.pending_baseline = None
            }
            Action::Move(n) => p.move_by(n),
            Action::File(i) => {
                if p.input.take().is_some() {
                    p.cursor = 0;
                }
                p.select(i)
            }
            Action::Filter => {
                p.input = None;
                p.direct = false;
                p.set_filter(Some(String::new()));
            }
            Action::TypePath => {
                p.set_filter(None);
                p.input = Some(String::new());
                p.cursor = 0;
            }
            Action::Parent => {
                let mut dir = p.dir.clone();
                dir.pop();
                if let Err(e) = p.visit(&dir) {
                    self.notify(e.message(self.lang), true);
                }
            }
            Action::Accept => {
                let Some(path) = p.choice() else {
                    self.fail(m::NEED_FILE);
                    return;
                };
                if let Err(e) = check_path(&path) {
                    self.notify(e.message(self.lang), true);
                    return;
                }
                if fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_dir()) {
                    if let Err(e) = p.visit(&path) {
                        self.notify(e.message(self.lang), true);
                    }
                } else if p.session {
                    self.restore_session(&path);
                } else {
                    self.open(path);
                }
            }
            _ => {}
        }
    }
}
