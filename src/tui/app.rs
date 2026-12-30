use std::fs;
use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use super::picker::{Picker, Purpose};
use super::report::{check_path, Issue, Report, Source};
use super::Lang;

pub(super) enum Notice {
    Failed(Issue),
    BaselineFailed(Issue),
    Reloaded,
    Sample,
    Duplicate,
    NeedPath,
    BadPaste,
    Removed,
    Restored,
    AtHome,
}

pub(super) struct LastView {
    pub current: Report,
    pub baseline: Option<Report>,
}

// Render and activate the same ordered actions for mouse, keys and shortcuts.
pub(super) struct Action {
    pub key: char,
    pub label: &'static str,
    pub description: &'static str,
}

pub(super) struct App {
    pub lang: Lang,
    pub current: Option<Report>,
    pub baseline: Option<Report>,
    pub picker: Option<Picker>,
    pub errors_tab: bool,
    pub help: bool,
    pub detail: bool,
    pub light: bool,
    pub home_index: usize,
    pub last: Option<LastView>,
    pub menu: Option<usize>,
    pub notice: Option<Notice>,
    removed: Option<Report>,
    focus: [usize; 2],
    dir: PathBuf,
}

impl App {
    pub fn new(lang: Lang, dir: PathBuf) -> Self {
        Self {
            lang,
            dir,
            current: None,
            baseline: None,
            picker: None,
            errors_tab: false,
            help: false,
            detail: false,
            light: false,
            home_index: 0,
            last: None,
            menu: None,
            removed: None,
            notice: None,
            focus: [0, 0],
        }
    }

    pub fn demo(&mut self) {
        self.present(Report::demo(false), Some(Report::demo(true)));
    }

    fn present(&mut self, current: Report, baseline: Option<Report>) {
        if let Some(parent) = current
            .path()
            .and_then(|path| path.parent())
            .filter(|p| p.is_absolute())
        {
            self.dir = parent.to_owned();
        }
        self.current = Some(current);
        self.baseline = baseline;
        self.errors_tab = false;
        self.focus = [self.initial_metric(), 0];
        self.last = None;
        self.removed = None;
        self.notice = None;
        self.picker = None;
        self.menu = None;
        self.home_index = 0;
    }

    fn initial_metric(&self) -> usize {
        let (Some(a), Some(b)) = (&self.current, &self.baseline) else {
            return 1;
        };
        let (a, b) = (&a.summary, &b.summary);
        // Prefer an actual difference on first open. A resumed view keeps the user's selection.
        [
            (5, a.errors, b.errors),
            (1, a.completed, b.completed),
            (3, a.matched, b.matched),
            (2, a.requests, b.requests),
            (4, a.filtered, b.filtered),
            (6, a.skipped, b.skipped),
            (0, a.total, b.total),
        ]
        .into_iter()
        .find_map(|(index, a, b)| (a != b).then_some(index))
        .unwrap_or(1)
    }

    pub fn home_actions(&self) -> Vec<Action> {
        let t = |zh, en| self.lang.t(zh, en);
        let mut list = Vec::new();
        if self.last.is_some() {
            list.push(Action {
                key: 'v',
                label: t("继续上次查看", "Resume last view"),
                description: t(
                    "回到原来的文件和指标",
                    "Return to the same files and metric",
                ),
            });
        }
        list.extend([
            Action {
                key: 'o',
                label: t("打开一份摘要", "Open a summary"),
                description: t("预览本地 JSON 文件", "Preview a local JSON file"),
            },
            Action {
                key: 'c',
                label: t("对比两份摘要", "Compare two summaries"),
                description: t("先选当前文件，再选基准", "Current file, then baseline"),
            },
            Action {
                key: 'd',
                label: t("体验示例", "Try the demo"),
                description: t("用内置数据了解对比结果", "Explore two sample files"),
            },
            Action {
                key: 'q',
                label: t("退出", "Quit"),
                description: t("结束本次查看，不保存历史", "Close without saving history"),
            },
        ]);
        list
    }

    pub fn report_actions(&self) -> Vec<Action> {
        let t = |zh, en| self.lang.t(zh, en);
        let mut list = Vec::new();
        let compare = if self.baseline.is_some() {
            t("更换基准摘要", "Replace baseline")
        } else {
            t("添加基准摘要", "Add a baseline")
        };
        list.push(Action {
            key: 'c',
            label: compare,
            description: t(
                "保留当前文件，另选一份对比",
                "Keep the current file and choose another",
            ),
        });
        if self.baseline.is_some() {
            list.extend([
                Action {
                    key: 's',
                    label: t("交换当前与基准", "Swap the two files"),
                    description: t("反过来查看差值和变化幅度", "Reverse the comparison"),
                },
                Action {
                    key: 'x',
                    label: t("移除基准", "Remove baseline"),
                    description: t(
                        "只看当前摘要，可撤销",
                        "Show the current summary only. You can undo this.",
                    ),
                },
            ]);
        } else if self.removed.is_some() {
            list.push(Action {
                key: 'u',
                label: t("撤销移除", "Undo removal"),
                description: t("恢复刚才的基准摘要", "Restore the previous baseline"),
            });
        }
        if [&self.current, &self.baseline]
            .iter()
            .any(|r| r.as_ref().and_then(Report::path).is_some())
        {
            list.push(Action {
                key: 'r',
                label: t("重新读取", "Reload files"),
                description: t(
                    "读取最新数字，出错时保留原值",
                    "Keep the previous values if a read fails",
                ),
            });
        }
        list.extend([
            Action {
                key: 'o',
                label: t("打开其他摘要", "Open another summary"),
                description: t(
                    "打开成功后结束本次对比",
                    "Start a new view after opening the file",
                ),
            },
            Action {
                key: '?',
                label: t("快捷键", "Keyboard shortcuts"),
                description: t("查看可用的操作和按键", "Learn the available controls"),
            },
            Action {
                key: 'h',
                label: t("返回首页", "Back to home"),
                description: t(
                    "保留当前进度，稍后继续",
                    "Resume this view later in the session",
                ),
            },
        ]);
        list
    }
    pub fn selected_metric(&self) -> usize {
        self.focus[usize::from(self.errors_tab)]
    }

    pub fn focus_metric(&mut self, index: usize) {
        self.focus[usize::from(self.errors_tab)] = index.min(if self.errors_tab { 7 } else { 6 });
    }

    pub fn open(&mut self, path: PathBuf, baseline: bool) {
        match Report::open(path) {
            Ok(report) if baseline => self.set_baseline(report),
            Ok(report) => self.present(report, None),
            Err(e) if baseline => self.notice = Some(Notice::BaselineFailed(e)),
            Err(e) => self.notice = Some(Notice::Failed(e)),
        }
    }

    fn set_baseline(&mut self, report: Report) {
        let adding = self.baseline.is_none();
        self.baseline = Some(report);
        if adding && self.focus[0] == 1 {
            self.focus[0] = self.initial_metric();
        }
        self.removed = None;
        self.notice = None;
        self.picker = None;
    }

    // A direct path starts without visiting or previewing the working directory.
    // Cancel returns to the screen where the paste began.
    fn enter_path(&mut self) {
        let mut picker = Picker::new(self.dir.clone(), Purpose::Open);
        picker.direct = true;
        picker.input = Some(String::new());
        self.picker = Some(picker);
    }

    fn browse(&mut self, purpose: Purpose) {
        let path = match &purpose {
            Purpose::Baseline(_) => self
                .baseline
                .as_ref()
                .and_then(Report::path)
                .or_else(|| purpose.current_path()),
            _ => purpose.current_path(),
        };
        let dir = path
            .and_then(|p| p.parent())
            .filter(|p| p.is_absolute())
            .unwrap_or(&self.dir)
            .to_owned();
        let mut picker = Picker::new(dir.clone(), purpose);
        if let Err(e) = picker.visit(&dir) {
            self.notice = Some(Notice::Failed(e));
        }
        self.picker = Some(picker);
    }

    fn reload(&mut self) -> Notice {
        // Replace the snapshot only after both reads have succeeded.
        let read = |slot: &Option<Report>| match slot.as_ref().map(|report| &report.source) {
            Some(Source::File(path)) => Report::open(path.clone()).map(Some),
            _ => Ok(None),
        };
        let (current, baseline) = match (read(&self.current), read(&self.baseline)) {
            (Err(error), _) => return Notice::Failed(error),
            (_, Err(error)) => return Notice::BaselineFailed(error),
            (Ok(None), Ok(None)) => return Notice::Sample,
            (Ok(current), Ok(baseline)) => (current, baseline),
        };
        if let Some(report) = current {
            self.current = Some(report);
        }
        if let Some(report) = baseline {
            self.baseline = Some(report);
        }
        Notice::Reloaded
    }

    pub fn paste(&mut self, text: &str) {
        if self.help || self.detail || self.menu.is_some() {
            return;
        }
        let text = text.trim_end_matches(['\r', '\n']);
        if text.is_empty() {
            return;
        }
        if text.chars().any(char::is_control) || text.len() > super::picker::MAX_INPUT {
            self.notice = Some(Notice::BadPaste);
            return;
        }
        // A paste fills the path field. Only Enter actually opens the file.
        if self.picker.is_none() {
            self.enter_path();
        }
        if let Some(picker) = self.picker.as_mut() {
            if !picker.typing() {
                picker.input = Some(String::new());
            }
            self.notice = (!picker.type_text(text)).then_some(Notice::BadPaste);
        }
    }

    // Return true only for an explicit quit action.
    pub fn key(&mut self, event: KeyEvent) -> bool {
        use KeyCode::*;
        if event.kind == KeyEventKind::Release {
            return false;
        }
        let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && matches!(event.code, Char('c' | 'C')) {
            return true;
        }
        if event.kind == KeyEventKind::Repeat
            && !matches!(
                event.code,
                Up | Down | PageUp | PageDown | Backspace | Delete
            )
            && !(self.picker.as_ref().is_some_and(Picker::typing)
                && matches!(event.code, Left | Right))
        {
            return false;
        }
        if event.code == F(2) {
            self.lang.toggle();
            return false;
        }
        if self.picker.as_ref().is_some_and(Picker::typing) {
            self.notice = None;
            self.edit_text(event.code, ctrl);
            return false;
        }
        if ctrl
            && matches!(event.code, Char('v' | 'V'))
            && !self.help
            && !self.detail
            && self.menu.is_none()
        {
            if let Some(picker) = &mut self.picker {
                picker.input = Some(String::new());
            } else {
                self.enter_path();
            }
            return false;
        }
        let key = match event.code {
            Char('j') => Down,
            Char('k') => Up,
            Char(c) => Char(c.to_ascii_lowercase()),
            code => code,
        };
        match key {
            Char('l') => self.lang.toggle(),
            Char('t') => self.light = !self.light,
            Char('q') => return true,
            Char('?') if self.menu.is_some() && !self.help => self.execute_action('?'),
            Char('?') | F(1) => self.help = !self.help,
            _ if self.help => {
                if matches!(key, Esc | Enter) {
                    self.help = false;
                }
            }
            _ if self.detail => match key {
                Esc | Enter => self.detail = false,
                Up | Down | Home | End => self.report_key(key),
                _ => {}
            },
            _ if self.menu.is_some() => self.menu_key(key),
            _ => {
                self.notice = None;
                if self.picker.is_some() {
                    self.picker_key(key);
                } else if self.current.is_some() {
                    self.report_key(key);
                } else {
                    return self.home_key(key);
                }
            }
        }
        false
    }

    fn home_key(&mut self, key: KeyCode) -> bool {
        use KeyCode::*;
        let actions = self.home_actions();
        let count = actions.len();
        match key {
            Esc => self.notice = Some(Notice::AtHome),
            Up | BackTab => self.home_index = (self.home_index + count - 1) % count,
            Down | Tab => self.home_index = (self.home_index + 1) % count,
            Home => self.home_index = 0,
            End => self.home_index = count - 1,
            Enter => return self.home_key(Char(actions[self.home_index].key)),
            Char('v') => {
                if let Some(last) = self.last.take() {
                    self.current = Some(last.current);
                    self.baseline = last.baseline;
                    self.home_index = 0;
                }
            }
            Char('o') => self.browse(Purpose::Open),
            Char('p') => self.enter_path(),
            Char('c') => self.browse(Purpose::Current),
            Char('d') => self.demo(),
            Char('q') => return true,
            _ => {}
        }
        false
    }

    fn menu_key(&mut self, key: KeyCode) {
        use KeyCode::*;
        let actions = self.report_actions();
        let count = actions.len();
        let index = self.menu.unwrap_or(0);
        match key {
            Esc | Char(' ' | 'm') => self.menu = None,
            Up | BackTab => self.menu = Some((index + count - 1) % count),
            Down | Tab => self.menu = Some((index + 1) % count),
            Home => self.menu = Some(0),
            End => self.menu = Some(count - 1),
            Enter => self.execute_action(actions[index].key),
            Char(c) if actions.iter().any(|a| a.key == c) => self.execute_action(c),
            _ => {}
        }
    }

    fn execute_action(&mut self, key: char) {
        self.menu = None;
        self.notice = None;
        if key == '?' {
            self.help = true;
        } else {
            self.report_key(KeyCode::Char(key));
        }
    }

    fn report_key(&mut self, key: KeyCode) {
        use KeyCode::*;
        match key {
            Esc | Char('h') => {
                if let Some(current) = self.current.take() {
                    self.last = Some(LastView {
                        current,
                        baseline: self.baseline.take(),
                    });
                }
                self.home_index = 0;
            }
            Char(' ' | 'm') => self.menu = Some(0),
            Tab | BackTab | Left | Right => self.errors_tab = !self.errors_tab,
            Char('1') => self.errors_tab = false,
            Char('2') => self.errors_tab = true,
            Enter => self.detail = true,
            Up | Down => {
                let count = if self.errors_tab { 8 } else { 7 };
                let step = if key == Up { count - 1 } else { 1 };
                self.focus_metric((self.selected_metric() + step) % count);
            }
            Home => self.focus_metric(0),
            End => self.focus_metric(usize::MAX),
            Char('o') => self.browse(Purpose::Open),
            Char('p') => self.enter_path(),
            Char('c') => {
                let current = self
                    .current
                    .as_ref()
                    .and_then(Report::path)
                    .map(PathBuf::from);
                self.browse(Purpose::Baseline(current));
            }
            Char('x') if self.baseline.is_some() => {
                self.removed = self.baseline.take();
                self.notice = Some(Notice::Removed);
            }
            Char('u') if self.removed.is_some() => {
                self.baseline = self.removed.take();
                self.notice = Some(Notice::Restored);
            }
            Char('s') if self.baseline.is_some() => {
                std::mem::swap(&mut self.current, &mut self.baseline);
            }
            Char('r') => self.notice = Some(self.reload()),
            _ => {}
        }
    }

    fn edit_text(&mut self, key: KeyCode, ctrl: bool) {
        use KeyCode::*;
        let Some(picker) = &mut self.picker else {
            return;
        };
        let filtering = picker.filter.is_some();
        match key {
            Esc if filtering => picker.set_filter(None),
            Esc if picker.direct => self.picker = None,
            Esc => {
                picker.input = None;
                picker.cursor = 0;
            }
            Enter => self.choose(),
            Up if filtering => picker.move_by(-1),
            Down if filtering => picker.move_by(1),
            Left | Right | Home | End | Delete | Backspace => picker.edit(key),
            Char('u' | 'U') if ctrl => picker.edit(key),
            Char(c) if !ctrl => {
                if !picker.type_text(&c.to_string()) {
                    self.notice = Some(Notice::BadPaste);
                }
            }
            _ => {}
        }
    }

    fn picker_key(&mut self, key: KeyCode) {
        use KeyCode::*;
        let Some(picker) = &mut self.picker else {
            return;
        };
        match key {
            Esc => {
                self.picker = match self.picker.take().map(|p| p.purpose) {
                    Some(Purpose::Second { first, .. }) => Some(*first),
                    _ => None,
                };
            }
            Up => picker.move_by(-1),
            Down => picker.move_by(1),
            Home => picker.move_by(isize::MIN),
            End => picker.move_by(isize::MAX),
            PageUp => picker.move_by(-8),
            PageDown => picker.move_by(8),
            Char('p') => picker.input = Some(String::new()),
            Char('/') => picker.set_filter(Some(String::new())),
            Backspace | Left | Char('r') => {
                let mut dir = picker.dir.clone();
                if key != Char('r') {
                    dir.pop();
                }
                if let Err(e) = picker.visit(&dir) {
                    self.notice = Some(Notice::Failed(e));
                }
            }
            Enter | Right => self.choose(),
            _ => {}
        }
    }

    fn choose(&mut self) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        let Some(path) = picker.choice() else {
            if picker.input.is_some() {
                self.notice = Some(Notice::NeedPath);
            } else if picker.filter.is_some() {
                picker.set_filter(Some(String::new()));
            } else {
                picker.input = Some(String::new());
            }
            return;
        };
        let kind = check_path(&path).and_then(|()| Ok(fs::symlink_metadata(&path)?.file_type()));
        match kind {
            Ok(kind) if kind.is_dir() => {
                if let Err(e) = picker.visit(&path) {
                    self.notice = Some(Notice::Failed(e));
                }
            }
            Ok(kind)
                if kind.is_file()
                    && picker.purpose.current_path().is_some_and(|current| {
                        current == path
                            || current
                                .canonicalize()
                                .is_ok_and(|p| path.canonicalize().is_ok_and(|q| p == q))
                    }) =>
            {
                self.notice = Some(Notice::Duplicate)
            }
            Ok(_) => match Report::open(path) {
                Ok(report) => self.confirm(report),
                Err(e) => self.notice = Some(Notice::Failed(e)),
            },
            Err(e) => self.notice = Some(Notice::Failed(e)),
        }
    }

    fn confirm(&mut self, report: Report) {
        let Some(picker) = self.picker.take() else {
            return;
        };
        match picker.purpose {
            Purpose::Open => self.present(report, None),
            Purpose::Current => self.browse(Purpose::Second {
                current: Box::new(report),
                first: Box::new(picker),
            }),
            Purpose::Second { current, .. } => self.present(*current, Some(report)),
            Purpose::Baseline(_) => self.set_baseline(report),
        }
    }
}
