use super::super::{
    action::{Action, Cmd},
    i18n::{self as m, Label, Lang},
    manager::Manager,
    picker::Picker,
    report::Summary,
    ui::theme::{Mode, Theme},
};
use super::{
    dialog::{Dialog, Editor, ListKind},
    task::{Source, Tab},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub struct App {
    pub lang: Lang,
    pub theme: Theme,
    pub ascii: bool,
    pub collapsed: bool,
    pub sidebar: bool,
    pub manager: Manager,
    pub dialog: Option<Dialog>,
    pub picker: Option<Picker>,
    pub notice: Option<(String, Instant, bool)>,
    pub now: Instant,
    last_frame: Instant,
    pub dir: PathBuf,
    pub last_interrupt: Option<Instant>,
    pub last_click: Option<(Instant, Action)>,
    pub quit: bool,
}
impl App {
    pub fn new(lang: Lang, mode: Mode, ascii: bool, dir: PathBuf) -> Self {
        let mut manager = Manager::default();
        manager.draft(lang, false);
        Self {
            lang,
            theme: Theme::detect(mode),
            ascii,
            collapsed: false,
            sidebar: false,
            manager,
            dialog: None,
            picker: None,
            notice: None,
            now: Instant::now(),
            last_frame: Instant::now(),
            dir,
            last_interrupt: None,
            last_click: None,
            quit: false,
        }
    }
    pub fn t(&self, label: Label) -> &'static str {
        self.lang.t(label)
    }
    pub fn notify(&mut self, msg: impl Into<String>, error: bool) {
        self.notice = Some((msg.into(), self.now + Duration::from_secs(3), error));
    }
    pub fn info(&mut self, l: Label) {
        self.notify(self.t(l), false)
    }
    pub fn fail(&mut self, l: Label) {
        self.notify(self.t(l), true)
    }
    pub fn tick(&mut self, now: Instant) -> bool {
        self.now = now;
        let expired = self.notice.as_ref().is_some_and(|(_, t, _)| now >= *t);
        if expired {
            self.notice = None;
        }
        let elapsed = now.saturating_duration_since(self.last_frame);
        let mut dirty = self.manager.expire(now) || expired;
        if elapsed >= Duration::from_millis(70) {
            self.last_frame = now;
            dirty |= self.advance_demos(elapsed);
        }
        dirty
    }
    pub fn open(&mut self, path: PathBuf) -> bool {
        match Summary::open(path.clone()) {
            Err(e) => {
                self.notify(e.message(self.lang), true);
                false
            }
            Ok(data) => {
                if let Some(parent) = path.parent() {
                    self.dir = parent.to_path_buf();
                }
                self.manager.load(Source::File(path), data);
                self.picker = None;
                self.sidebar = false;
                self.info(m::LOADED);
                true
            }
        }
    }
    pub fn reload(&mut self) {
        let Some(task) = self.manager.task_mut() else {
            return;
        };
        let Source::File(path) = &task.source else {
            return;
        };
        match Summary::open(path.clone()) {
            Err(e) => {
                task.log(m::CANNOT_READ, true);
                self.notify(e.message(self.lang), true)
            }
            Ok(data) => {
                task.log(m::RELOADED, false);
                task.data = Some(data);
                if task.tab == Tab::Setup {
                    task.tab = Tab::Results;
                }
                task.select(task.cursor());
                self.info(m::RELOADED)
            }
        }
    }
    pub fn jump(&mut self, slot: usize) {
        if slot > self.manager.tasks.len() {
            self.fail(m::NO_TASK);
            return;
        }
        self.manager.show(slot);
        self.manager.mark_seen();
        self.sidebar = false;
    }
    pub fn tab(&mut self, tab: Tab) {
        if let Some(t) = self.manager.task_mut() {
            t.tab = tab;
            self.manager.active = Some(t.id);
            self.manager.mark_seen();
            self.sidebar = false;
        }
    }
    pub fn command(&mut self, c: Cmd) {
        use Cmd::*;
        if let Some(reason) = c.disabled(self) {
            self.fail(reason);
            return;
        }
        if let Some(tab) = c.tab() {
            self.tab(tab);
            return;
        }
        match c {
            New => self.list(ListKind::New),
            Blank | Clone => {
                self.manager.draft(self.lang, c == Clone);
                self.sidebar = false;
            }
            Open | Path => self.browse(c == Path),
            Demo => {
                self.manager.demo();
                self.sidebar = false;
            }
            Overview => self.jump(0),
            Previous | Next => {
                let len = self.manager.tasks.len();
                let current = if self.manager.active.is_none() {
                    0
                } else {
                    self.manager.current() + 1
                };
                let next = if c == Next {
                    (current + 1) % (len + 1)
                } else {
                    current.checked_sub(1).unwrap_or(len)
                };
                self.jump(next);
            }
            Up | Down => {
                self.manager.shift(if c == Up { -1 } else { 1 });
            }
            Focus => self.sidebar = !self.sidebar,
            Collapse => self.collapsed = !self.collapsed,
            Language => self.lang = self.lang.other(),
            Theme => {
                self.theme = self.theme.next();
                self.info(self.theme.mode.label());
            }
            Ascii => self.ascii = !self.ascii,
            Palette => self.list(ListKind::Palette),
            Help => self.list(ListKind::Help),
            Menu => self.list(ListKind::Task),
            Rename => {
                let name = self
                    .manager
                    .task()
                    .map(|t| t.label(self.lang))
                    .unwrap_or_default();
                self.dialog = Some(Dialog::Rename(Editor::new(name)));
            }
            Mark => self.manager.mark(),
            SortNext | SortPrev => {
                use super::overview::Column;
                let len = Column::ALL.len();
                let index =
                    (self.manager.sort as usize + if c == SortNext { 1 } else { len - 1 }) % len;
                self.manager.sort_by(Column::ALL[index]);
                self.info(self.manager.sort.label())
            }
            Limit => self.dialog = Some(Dialog::Limit(Editor::new(self.manager.limit.to_string()))),
            Reload => self.reload(),
            Pause | PauseAll | Faster | Slower | Restart => self.control_demo(c),
            Stop => self.dialog = Some(Dialog::Confirm(Stop, 0)),
            Remove => self.dialog = Some(Dialog::Confirm(Remove, 0)),
            Quit => {
                if self
                    .manager
                    .tasks
                    .iter()
                    .any(|t| t.dirty || t.in_progress())
                {
                    self.dialog = Some(Dialog::Confirm(Quit, 0))
                } else {
                    self.quit = true
                }
            }
            Undo => {
                self.manager.undo();
                self.info(m::RESTORED);
            }
            Move => self.move_by(1),
            Back => self.back(),
            Enter => self.enter(),
            Setup | Results | Errors | Logs => unreachable!(),
        }
    }
    pub fn enter(&mut self) {
        if self.sidebar {
            self.sidebar = false;
            return;
        }
        if self.manager.active.is_none() {
            if self.manager.tasks.is_empty() {
                self.list(ListKind::New)
            } else {
                self.jump(self.manager.row + 1)
            }
            return;
        }
        let Some(t) = self.manager.task() else { return };
        match t.tab {
            Tab::Setup => self.command(self.setup_actions()[t.cursor()]),
            _ if t.len() == 0 => self.fail(m::NEED_DATA),
            _ => self.dialog = Some(Dialog::Detail),
        }
    }
    pub fn setup_actions(&self) -> [Cmd; 4] {
        let first = if self
            .manager
            .task()
            .is_some_and(|t| matches!(t.source, Source::File(_)))
        {
            Cmd::Reload
        } else {
            Cmd::Open
        };
        [first, Cmd::Path, Cmd::Demo, Cmd::Rename]
    }
    pub fn back(&mut self) {
        if self.dialog.take().is_some() {
            return;
        }
        if self.picker.take().is_some() {
            return;
        }
        if self.manager.active.is_none() && !self.manager.marks.is_empty() {
            self.manager.marks.clear();
            return;
        }
        if self.sidebar {
            self.sidebar = false;
            return;
        }
        if self.manager.active.is_some()
            && self
                .manager
                .task()
                .is_some_and(|t| t.tab != Tab::Results && t.data.is_some())
        {
            self.tab(Tab::Results)
        } else {
            self.jump(0)
        }
    }
    pub fn move_by(&mut self, n: isize) {
        let change = |i: usize, len: usize| i.saturating_add_signed(n).min(len.saturating_sub(1));
        if self.sidebar {
            let current = if self.manager.active.is_some() {
                self.manager.current() + 1
            } else {
                0
            };
            self.manager
                .show(change(current, self.manager.tasks.len() + 1));
        } else if self.manager.active.is_none() {
            self.manager.move_overview(n, self.lang)
        } else if let Some(t) = self.manager.task_mut() {
            t.select(change(t.cursor(), t.len()))
        }
    }
    pub fn dispatch(&mut self, action: Action) {
        self.notice = None;
        if self.dialog.is_some() {
            self.dialog_action(action);
            return;
        }
        if self.picker.is_some() {
            self.picker_action(action);
            return;
        }
        match action {
            Action::Run(c) => self.command(c),
            Action::Sort(field) => self.manager.sort_by(field),
            Action::MarkRow(n) => {
                self.manager.row = n;
                self.command(Cmd::Mark)
            }
            Action::Jump(n) => self.jump(n),
            Action::Move(n) => self.move_by(n),
            Action::Select(n) => {
                self.sidebar = false;
                if self.manager.active.is_none() {
                    self.manager.row = n.min(self.manager.tasks.len().saturating_sub(1));
                } else if let Some(t) = self.manager.task_mut() {
                    t.select(n);
                }
            }
            _ => {}
        }
    }
}
