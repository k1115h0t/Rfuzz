use super::super::{
    action::{Action, Cmd},
    i18n::{self as m, Label},
    picker::MAX_INPUT,
};
use super::app::App;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Default)]
pub struct Editor {
    pub value: String,
    pub cursor: usize,
}
impl Editor {
    pub fn new(value: String) -> Self {
        let cursor = value.len();
        Self { value, cursor }
    }
    pub fn insert(&mut self, text: &str) -> bool {
        if self.value.len() + text.len() > MAX_INPUT || text.chars().any(char::is_control) {
            return false;
        }
        self.value.insert_str(self.cursor, text);
        self.cursor += text.len();
        true
    }
    pub fn key(&mut self, k: KeyEvent) -> bool {
        use KeyCode::*;
        let c = self.cursor;
        let prev = self.value[..c]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i);
        let next = c + self.value[c..].chars().next().map_or(0, char::len_utf8);
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            Char('u' | 'U') if ctrl => {
                self.value.clear();
                self.cursor = 0;
            }
            Char(ch) if !ctrl && !k.modifiers.contains(KeyModifiers::ALT) => {
                return self.insert(&ch.to_string())
            }
            Left => self.cursor = prev,
            Right => self.cursor = next,
            Home => self.cursor = 0,
            End => self.cursor = self.value.len(),
            Backspace => {
                self.value.replace_range(prev..c, "");
                self.cursor = prev;
            }
            Delete => self.value.replace_range(c..next, ""),
            _ => {}
        }
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    New,
    Task,
    Help,
    Palette,
}
impl ListKind {
    pub fn label(self) -> Label {
        match self {
            Self::New => m::NEW,
            Self::Task => m::MENU,
            Self::Help => m::HELP,
            Self::Palette => m::PALETTE,
        }
    }
    pub fn items(self, query: &str) -> Vec<Cmd> {
        use Cmd::*;
        if self == Self::New {
            return vec![Blank, Clone, Open, Path, LoadSession, Demo];
        }
        if self == Self::Task {
            return vec![
                Rename, Clone, Reload, Compare, Export, PlaySample, Pause, Stop, Faster, Slower,
                Restart, Up, Down, Remove,
            ];
        }
        let mut entries: Vec<_> = Cmd::ALL
            .iter()
            .copied()
            .filter_map(|cmd| cmd.matches(query).map(|s| (s, cmd)))
            .collect();
        entries.sort_by_key(|(rank, _)| *rank);
        entries.into_iter().map(|(_, cmd)| cmd).collect()
    }
}

pub enum Dialog {
    List(ListKind, Editor, usize),
    Rename(Editor),
    Limit(Editor),
    Save(super::export::Save),
    Compare(Box<super::compare::Comparison>),
    Baseline(super::task::Id, Vec<super::task::Id>, usize),
    Detail,
    Confirm(Cmd, usize),
}

impl App {
    pub fn list(&mut self, kind: ListKind) {
        self.dialog = Some(Dialog::List(kind, Editor::default(), 0));
    }
    pub fn editing(&mut self) -> Option<&mut Editor> {
        match &mut self.dialog {
            Some(Dialog::Save(save)) if !save.overwrite => Some(&mut save.input),
            Some(Dialog::List(ListKind::Palette, editor, index)) => {
                *index = 0;
                Some(editor)
            }
            Some(Dialog::Rename(editor) | Dialog::Limit(editor)) => Some(editor),
            _ => None,
        }
    }
    pub fn dialog_action(&mut self, action: Action) {
        if action == Action::Dismiss {
            if let Some(Dialog::Save(s)) = &mut self.dialog {
                if s.overwrite {
                    s.overwrite = false;
                    return;
                }
            }
            if let Some(Dialog::Compare(c)) = &mut self.dialog {
                if c.detail {
                    c.detail = false;
                    return;
                }
            }
            self.dialog = None;
            return;
        }
        let mut accept = action == Action::Accept;
        match &mut self.dialog {
            Some(Dialog::Save(save)) => {
                if save.overwrite {
                    match action {
                        Action::Move(_) => save.choice = 1 - save.choice,
                        Action::Choice(i) => {
                            save.choice = i;
                            accept = true
                        }
                        _ => (),
                    }
                    if accept && save.choice == 0 {
                        save.overwrite = false;
                        return;
                    }
                } else if action == Action::Swap {
                    save.next_format()
                }
                if accept {
                    self.write_save()
                }
            }
            Some(Dialog::Compare(pair)) => pair.act(action),
            Some(Dialog::Baseline(first, ids, index)) => {
                match action {
                    Action::Move(n) => *index = index.saturating_add_signed(n).min(ids.len() - 1),
                    Action::MenuRow(i) => {
                        *index = i;
                        accept = true
                    }
                    _ => {}
                }
                if accept {
                    let (left, right) = (*first, ids[*index]);
                    self.show_comparison(left, right)
                }
            }
            Some(Dialog::List(kind, editor, index)) => {
                let items = kind.items(&editor.value);
                match action {
                    Action::Move(n) => {
                        *index = index
                            .saturating_add_signed(n)
                            .min(items.len().saturating_sub(1))
                    }
                    Action::MenuRow(r) => {
                        *index = r;
                        accept = true
                    }
                    _ => (),
                }
                if accept {
                    let Some(&cmd) = items.get(*index) else {
                        return;
                    };
                    if let Some(why) = cmd.disabled(self) {
                        self.fail(why);
                        return;
                    }
                    self.dialog = None;
                    self.command(cmd);
                }
            }
            Some(Dialog::Confirm(Cmd::Quit, _)) if action == Action::Run(Cmd::SaveSession) => {
                self.save_session()
            }
            Some(Dialog::Confirm(cmd, index)) => {
                match action {
                    Action::Move(_) => *index = 1 - *index,
                    Action::Choice(r) => {
                        *index = r;
                        accept = true
                    }
                    _ => {}
                }
                if accept {
                    let command = *cmd;
                    let confirmed = *index == 1;
                    self.dialog = None;
                    if !confirmed {
                        return;
                    }
                    match command {
                        Cmd::Remove => {
                            self.manager.remove(self.now);
                            self.info(m::DELETED);
                        }
                        Cmd::Quit => self.quit = true,
                        Cmd::Stop => self.control_demo(Cmd::Stop),
                        _ => {}
                    }
                }
            }
            Some(Dialog::Limit(editor)) if accept => {
                if let Ok(n @ 1..=16) = editor.value.trim().parse::<usize>() {
                    self.manager.limit = n;
                    self.manager.schedule();
                    self.dialog = None;
                } else {
                    self.fail(m::BAD_LIMIT)
                }
            }
            Some(Dialog::Rename(editor)) if accept => {
                let new_name = editor.value.trim().to_owned();
                if new_name.is_empty() || new_name.chars().count() > 96 {
                    self.fail(m::BAD_NAME);
                    return;
                }
                if let Some(t) = self.manager.task_mut() {
                    if t.label(self.lang) != new_name {
                        t.name = new_name;
                        t.dirty = true;
                        t.log(m::RENAMED, false);
                    }
                }
                self.dialog = None;
            }
            Some(Dialog::Detail) => match action {
                Action::Move(n) => self.move_by(n),
                Action::Accept => self.dialog = None,
                _ => {}
            },
            _ => {}
        }
    }
}
