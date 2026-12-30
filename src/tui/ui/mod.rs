mod chrome;
mod overview;
mod playback;
use super::state::playback::Phase;
mod compare;
mod dialogs;
mod layout;
mod setup;
mod text;
pub mod theme;
mod views;

use super::{
    action::{Action, Cmd},
    i18n::{self as m, Label},
    state::{
        app::App,
        dialog::{Dialog, ListKind},
        task::{Source, Tab, Task, FIELDS},
    },
};
use layout::{centered, rows, window};
use ratatui::{
    layout::{Constraint::*, Layout, Position, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState},
    Frame,
};
use text::{clean, clip, compact, number, pct, time};
use theme::Theme;

#[derive(Default)]
pub struct Targets(Vec<(Rect, Action)>);
impl Targets {
    pub fn hit(&self, x: u16, y: u16) -> Option<Action> {
        self.0
            .iter()
            .rev()
            .find(|(r, _)| r.contains(Position::new(x, y)))
            .map(|(_, a)| *a)
    }
}
struct Ui<'a, 't> {
    f: &'a mut Frame<'t>,
    a: &'a App,
    th: Theme,
    targets: &'a mut Targets,
    wide: bool,
    compact: bool,
}

impl Ui<'_, '_> {
    fn t(&self, l: Label) -> &'static str {
        self.a.t(l)
    }
    fn sym(&self, utf: &'static str, ascii: &'static str) -> &'static str {
        if self.a.ascii {
            ascii
        } else {
            utf
        }
    }
    fn mark(&self, active: bool) -> &'static str {
        if active {
            self.sym("▌", ">")
        } else {
            " "
        }
    }
    fn dash(&self) -> &'static str {
        self.sym("—", "-")
    }
    fn bind(&mut self, r: Rect, action: Action) {
        if !r.is_empty() {
            self.targets.0.push((r, action))
        }
    }
    fn block(&self, title: &str, focus: bool) -> Block<'static> {
        let th = self.th;
        let border = if focus { th.accent } else { th.faint };
        let heading = if focus { th.accent } else { th.text };
        let mut b = Block::bordered()
            .title(format!(" {} ", clean(title)).fg(heading).bold())
            .border_style(Style::new().fg(border));
        if self.a.ascii {
            b = b.border_set(ratatui::symbols::border::Set {
                top_left: "+",
                top_right: "+",
                bottom_left: "+",
                bottom_right: "+",
                vertical_left: "|",
                vertical_right: "|",
                horizontal_top: "-",
                horizontal_bottom: "-",
            });
        }
        b
    }
    fn panel(&mut self, area: Rect, title: &str, focus: bool) -> Rect {
        let b = self.block(title, focus);
        let inner = b.inner(area);
        self.f.render_widget(b, area);
        inner
    }
    fn line<'a>(&mut self, r: Rect, s: impl Into<Line<'a>>) {
        self.f.render_widget(s.into(), r)
    }
    // Reserve the last column only when a vertical scrollbar is actually visible.
    fn data_area(area: Rect, visible: u16, len: usize) -> Rect {
        let width = u16::from(visible >= 2 && len > usize::from(visible));
        Layout::horizontal([Min(1), Length(width)]).split(area)[0]
    }
    fn scroll(&mut self, r: Rect, len: usize, selected: usize) {
        if len > r.height as usize && r.height >= 2 {
            let mut state = ScrollbarState::new(len)
                .position(selected)
                .viewport_content_length(r.height as usize);
            let b = Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .thumb_symbol(self.sym("┃", "#"))
                .track_symbol(Some(self.sym("│", "|")))
                .begin_symbol(None)
                .end_symbol(None)
                .thumb_style(Style::new().fg(self.th.accent))
                .track_style(Style::new().fg(self.th.faint));
            self.f.render_stateful_widget(b, r, &mut state);
        }
    }
    fn buttons(&mut self, r: Rect, buttons: &[(&str, Label, Action)], align_end: bool) {
        let mut lines = vec![];
        let mut constraints = vec![];
        let mut width = 0;
        for &(key, label, act) in buttons {
            let line = Line::from(vec![
                format!(" {key} ").fg(self.th.accent),
                format!("{} ", self.t(label)).fg(self.th.dim),
            ]);
            let n = line.width() as u16;
            if width + n > r.width {
                continue;
            }
            width += n;
            constraints.push(Length(n));
            lines.push((line, act));
        }
        if lines.is_empty() {
            return;
        }
        let parts = Layout::horizontal(constraints)
            .flex(if align_end {
                ratatui::layout::Flex::End
            } else {
                ratatui::layout::Flex::Start
            })
            .split(r);
        for ((line, act), rect) in lines.into_iter().zip(parts.iter()) {
            self.line(*rect, line);
            self.bind(*rect, act)
        }
    }
    fn hints(&mut self, r: Rect, items: &[Cmd], right: bool) {
        let buttons: Vec<_> = items
            .iter()
            .map(|&c| {
                let key = if c == Cmd::Move {
                    self.sym("↑↓", "j/k")
                } else {
                    c.key()
                };
                let caption = if c == Cmd::Pause
                    && self
                        .a
                        .manager
                        .task()
                        .is_some_and(|t| t.phase() == Some(Phase::Paused))
                {
                    m::SHORT_RESUME
                } else {
                    c.spec().short
                };
                (key, caption, Action::Run(c))
            })
            .collect();
        self.buttons(r, &buttons, right)
    }
    fn popup(&mut self, area: Rect, title: Label, w: u16, h: u16) -> Rect {
        let box_area = centered(area, w, h);
        self.f.render_widget(Clear, box_area);
        let b = self.block(self.t(title), true).title_top(
            Line::from(format!(" Esc {} ", self.t(m::BACK)).fg(self.th.dim)).right_aligned(),
        );
        let inner = b.inner(box_area);
        self.f.render_widget(b, box_area);
        let [top, _] = Layout::vertical([Length(1), Min(0)]).areas(box_area);
        let [_, back] = Layout::horizontal([Min(1), Length(11)]).areas(top);
        self.bind(back, Action::Dismiss);
        inner
    }
}
pub fn render(f: &mut Frame, a: &App, targets: &mut Targets) {
    targets.0.clear();
    let area = f.area();
    if area.width < layout::MIN.0 || area.height < layout::MIN.1 {
        let playing = a
            .manager
            .tasks
            .iter()
            .filter(|t| t.phase() == Some(Phase::Playing))
            .count();
        let message = if matches!(a.dialog, Some(Dialog::Confirm(Cmd::Quit, _))) {
            format!(
                "{}\ny {}   n {}",
                a.t(m::QUIT_TITLE),
                a.t(m::QUIT),
                a.t(m::CANCEL)
            )
        } else {
            format!("{}\n{} {playing}", a.t(m::SMALL), a.t(m::PLAYING))
        };
        f.render_widget(Paragraph::new(message).wrap(Default::default()), area);
        return;
    }
    let r = layout::Regions::split(area, a.collapsed);
    let mut ui = Ui {
        f,
        a,
        th: a.theme,
        targets,
        wide: area.width >= layout::WIDE,
        compact: area.width < 70 || area.height < 24,
    };
    ui.header(r.top);
    ui.sidebar(r.side, r.strip);
    if a.manager.active.is_none() {
        ui.overview(r.main)
    } else {
        ui.task(r.main)
    }
    ui.footer(r.bottom);
    if a.dialog.is_some() || a.picker.is_some() {
        ui.targets.0.clear();
        let inactive = Style::new().fg(ui.th.faint).bg(ui.th.text).remove_modifier(
            ratatui::style::Modifier::BOLD
                | ratatui::style::Modifier::UNDERLINED
                | ratatui::style::Modifier::REVERSED,
        );
        ui.f.buffer_mut().set_style(r.main, inactive);
        ui.f.buffer_mut().set_style(r.side, inactive);
        ui.f.buffer_mut().set_style(r.strip, inactive);
        if let Some(dialog) = &a.dialog {
            ui.dialog(area, dialog)
        } else if let Some(p) = &a.picker {
            ui.picker(area, p)
        }
    }
}
