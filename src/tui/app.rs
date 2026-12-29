use std::fs;
use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use super::picker::Picker;
use super::report::{check_path, Issue, Report, Source};
use super::Lang;

pub(super) enum Notice {
    Failed(Issue),
    BaselineFailed(Issue),
    Reloaded,
    Sample,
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
    pub notice: Option<Notice>,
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
            notice: None,
            focus: [0, 0],
        }
    }

    pub fn demo(&mut self) {
        self.current = Some(Report::demo(false));
        self.baseline = Some(Report::demo(true));
        self.errors_tab = false;
        self.focus = [5, 0];
    }

    pub fn selected_metric(&self) -> usize {
        self.focus[usize::from(self.errors_tab)]
    }

    pub fn focus_metric(&mut self, index: usize) {
        self.focus[usize::from(self.errors_tab)] = index.min(if self.errors_tab { 7 } else { 6 });
    }

    pub fn open(&mut self, path: PathBuf, baseline: bool) {
        match Report::open(path.clone()) {
            Ok(report) => {
                if let Some(parent) = path.parent().filter(|p| p.is_absolute()) {
                    self.dir = parent.to_owned();
                }
                if baseline {
                    self.baseline = Some(report);
                } else {
                    self.current = Some(report);
                    self.baseline = None;
                    self.errors_tab = false;
                    self.focus = [1, 0];
                }
                self.picker = None;
                self.notice = None;
            }
            Err(e) if baseline => self.notice = Some(Notice::BaselineFailed(e)),
            Err(e) => self.notice = Some(Notice::Failed(e)),
        }
    }

    fn browse(&mut self, baseline: bool) {
        let mut picker = Picker::new(self.dir.clone(), baseline);
        if let Err(e) = picker.visit(&self.dir) {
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
        if let Some(picker) = self.picker.as_mut().filter(|picker| picker.typing()) {
            self.notice = None;
            picker.type_text(text);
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
            && !matches!(event.code, Up | Down | PageUp | PageDown | Backspace)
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
        match key {
            Esc => return true,
            Up | BackTab => self.home_index = (self.home_index + 3) % 4,
            Down | Tab => self.home_index = (self.home_index + 1) % 4,
            Enter => return self.home_key(Char(['o', 'd', '?', 'q'][self.home_index])),
            Char('o') => self.browse(false),
            Char('d') => self.demo(),
            Char('?') => self.help = true,
            Char('q') => return true,
            _ => {}
        }
        false
    }

    fn report_key(&mut self, key: KeyCode) {
        use KeyCode::*;
        match key {
            Esc => {
                self.current = None;
                self.baseline = None;
                self.home_index = 0;
            }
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
            Char('o') => self.browse(false),
            Char('c') => self.browse(true),
            Char('x') => self.baseline = None,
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
            Esc => picker.input = None,
            Enter => self.choose(),
            Up if filtering => picker.move_by(-1),
            Down if filtering => picker.move_by(1),
            Backspace | Char('u' | 'U') if key == Backspace || ctrl => {
                let Some(input) = picker.input.as_mut().or(picker.filter.as_mut()) else {
                    return;
                };
                if key == Backspace {
                    input.pop();
                } else {
                    input.clear();
                }
                if filtering {
                    picker.set_filter(picker.filter.clone());
                }
            }
            Char(c) if !ctrl => picker.type_text(&c.to_string()),
            _ => {}
        }
    }

    fn picker_key(&mut self, key: KeyCode) {
        use KeyCode::*;
        let Some(picker) = &mut self.picker else {
            return;
        };
        match key {
            Esc => self.picker = None,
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
        let Some(path) = picker.choice() else { return };
        let kind = check_path(&path).and_then(|()| Ok(fs::symlink_metadata(&path)?.file_type()));
        match kind {
            Ok(kind) if kind.is_dir() => {
                if let Err(e) = picker.visit(&path) {
                    self.notice = Some(Notice::Failed(e));
                }
            }
            Ok(_) => {
                let baseline = picker.baseline;
                self.open(path, baseline);
            }
            Err(e) => self.notice = Some(Notice::Failed(e)),
        }
    }
}
