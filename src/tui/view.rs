//! Shared terminal drawing primitives. Mouse targets use the exact rectangles drawn.
mod dashboard;
mod files;
mod highlights;
mod welcome;

use std::path::Path;

use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::crossterm::style::Colored;
use ratatui::layout::{Margin, Position, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};
use ratatui::Frame;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::app::{App, Notice};
use super::picker::{Picker, Purpose};
use super::report::{Report, Source, Summary};
use super::Lang;

const BG: Color = Color::Rgb(14, 16, 24);
const SURFACE: Color = Color::Rgb(20, 24, 36);
const LIFT: Color = Color::Rgb(29, 35, 51);
const EDGE: Color = Color::Rgb(62, 73, 99);
const HILITE: Color = Color::Rgb(39, 52, 77);
const TEXT: Color = Color::Rgb(227, 233, 249);
const MUTED: Color = Color::Rgb(153, 166, 195);
const CYAN: Color = Color::Rgb(98, 220, 220);
const BLUE: Color = Color::Rgb(133, 175, 255);
const VIOLET: Color = Color::Rgb(189, 159, 255);
const GREEN: Color = Color::Rgb(119, 224, 170);
const GOLD: Color = Color::Rgb(255, 202, 127);
const RED: Color = Color::Rgb(255, 134, 152);

const MIN_WIDTH: u16 = 54;
const MIN_HEIGHT: u16 = 17;

// Remap each semantic color across the complete frame, including popovers.
fn apply_light_theme(frame: &mut Frame) {
    let paper = |color| match color {
        BG => Color::Rgb(239, 242, 249),
        SURFACE => Color::Rgb(252, 253, 255),
        LIFT => Color::Rgb(220, 228, 244),
        EDGE => Color::Rgb(160, 174, 200),
        HILITE => Color::Rgb(217, 230, 255),
        TEXT => Color::Rgb(24, 33, 57),
        MUTED => Color::Rgb(75, 91, 117),
        CYAN => Color::Rgb(0, 107, 118),
        Color::Rgb(108, 198, 240) => Color::Rgb(17, 100, 160),
        BLUE => Color::Rgb(39, 77, 181),
        Color::Rgb(160, 162, 255) => Color::Rgb(82, 72, 188),
        VIOLET => Color::Rgb(113, 58, 177),
        GREEN => Color::Rgb(9, 116, 79),
        GOLD => Color::Rgb(160, 86, 14),
        RED => Color::Rgb(182, 45, 78),
        other => other,
    };
    for cell in &mut frame.buffer_mut().content {
        cell.fg = paper(cell.fg);
        cell.bg = paper(cell.bg);
    }
}

fn row(area: Rect, n: u16) -> Rect {
    Rect::new(area.x, area.y + n, area.width, 1)
}

fn slice(area: Rect, x: u16, width: u16) -> Rect {
    Rect::new(
        area.x + x,
        area.y,
        width.min(area.width.saturating_sub(x)),
        area.height,
    )
}

fn tail(area: Rect, width: u16) -> Rect {
    slice(area, area.width.saturating_sub(width), width)
}

fn inset(area: Rect, x: u16, y: u16) -> Rect {
    area.inner(Margin::new(x, y))
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let (w, h) = (area.width.min(width), area.height.min(height));
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

fn clean_tail(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let clean: String = text.chars().map(|c| {
        if c.is_control() || matches!(c, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            '�'
        } else { c }
    }).collect();
    if clean.width() <= width {
        return clean;
    }
    let mut space = width - 1;
    let mut start = clean.len();
    for (i, c) in clean.char_indices().rev() {
        let Some(left) = space.checked_sub(c.width().unwrap_or(0)) else {
            break;
        };
        space = left;
        start = i;
    }
    format!("…{}", &clean[start..])
}

fn path_label(path: &Path, width: u16) -> String {
    clean_tail(&path.to_string_lossy(), width as usize)
}

fn name(path: &Path, width: u16) -> String {
    clean_tail(
        &path.file_name().unwrap_or_default().to_string_lossy(),
        width as usize,
    )
}

fn report_name(report: &Report, lang: Lang, width: u16) -> String {
    match &report.source {
        Source::File(p) => name(p, width),
        Source::ExampleA => lang.t("示例 A", "Sample A").to_owned(),
        Source::ExampleB => lang.t("示例 B", "Sample B").to_owned(),
    }
}

fn number(n: i128, width: u16, signed: bool) -> String {
    let sign = if signed && n > 0 { "+" } else { "" };
    let raw = format!("{sign}{n}");
    let digits = n.unsigned_abs().to_string();
    let spaced = raw.len() + (digits.len() - 1) / 3;
    if spaced <= width as usize {
        let mut out = String::with_capacity(spaced);
        out.push_str(if n < 0 { "-" } else { sign });
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i) % 3 == 0 {
                out.push(',');
            }
            out.push(c);
        }
        out
    } else if raw.len() <= width as usize {
        raw
    } else {
        let precision = width.saturating_sub(7).min(3) as usize;
        let label = format!("~{sign}{:.*e}", precision, n as f64);
        if label.len() <= width as usize {
            label
        } else {
            "…".into()
        }
    }
}

fn pct(n: u64, total: u64) -> String {
    if total == 0 || n > total {
        return "—".to_owned();
    }
    let tenths = (n as u128 * 1000 + total as u128 / 2) / total as u128;
    if n > 0 && tenths == 0 {
        return "<0.1%".into();
    }
    if n < total && tenths == 1000 {
        return ">99.9%".into();
    }
    format!("{}.{:01}%", tenths / 10, tenths % 10)
}

#[derive(Clone, Copy)]
enum Target {
    Key(KeyCode),
    Metric(usize),
    File(usize),
}

#[derive(Default)]
pub(super) struct Targets(Vec<(Rect, Target)>);

impl Targets {
    pub fn mouse(&self, app: &mut App, event: MouseEvent) -> bool {
        use KeyCode::*;
        let code = match event.kind {
            MouseEventKind::ScrollUp => Up,
            MouseEventKind::ScrollDown => Down,
            MouseEventKind::Down(MouseButton::Left) => {
                let pos = Position::new(event.column, event.row);
                let Some((_, action)) = self.0.iter().rev().find(|(r, _)| r.contains(pos)) else {
                    return false;
                };
                match *action {
                    Target::Key(code) => code,
                    Target::Metric(index) => {
                        if index == app.selected_metric() {
                            return app.key(KeyEvent::new(Enter, KeyModifiers::NONE));
                        }
                        app.focus_metric(index);
                        app.notice = None;
                        return false;
                    }
                    Target::File(index) => {
                        let Some(picker) = &mut app.picker else {
                            return false;
                        };
                        if picker.selected != index {
                            picker.select(index);
                            app.notice = None;
                            return false;
                        }
                        Enter
                    }
                }
            }
            _ => return false,
        };
        if code == Char('\u{15}') {
            app.key(KeyEvent::new(Char('u'), KeyModifiers::CONTROL))
        } else {
            app.key(KeyEvent::new(code, KeyModifiers::NONE))
        }
    }
}

struct Ui<'a, 'b> {
    frame: &'a mut Frame<'b>,
    lang: Lang,
    targets: &'a mut Targets,
}

impl Ui<'_, '_> {
    fn line<'t>(&mut self, area: Rect, text: impl Into<Line<'t>>) {
        let line = text.into();
        let style = line.style;
        self.frame
            .render_widget(Paragraph::new(line).style(style), area);
    }

    fn right<'t>(&mut self, area: Rect, text: impl Into<Line<'t>>) {
        self.line(area, text.into().right_aligned());
    }

    fn center<'t>(&mut self, area: Rect, text: impl Into<Line<'t>>) {
        self.line(area, text.into().centered());
    }

    fn paint(&mut self, area: Rect, color: Color) {
        self.frame.render_widget(Block::new().bg(color), area);
    }

    fn panel(&mut self, area: Rect, title: &str, accent: Color, focused: bool) -> Rect {
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(if focused { accent } else { EDGE })
            .title(format!(" {title} ").fg(accent).bold())
            .bg(SURFACE);
        self.frame.render_widget(block, area);
        inset(area, 2, 1)
    }

    fn bind(&mut self, area: Rect, key: KeyCode) {
        self.targets.0.push((area, Target::Key(key)));
    }

    fn meter(&mut self, area: Rect, value: u64, max: u64, color: Color) {
        let length = area.width as usize;
        let ticks = if max == 0 || value == 0 || value > max {
            0
        } else {
            ((value as u128 * length as u128 + max as u128 / 2) / max as u128).max(1) as usize
        };
        let filled = "━".repeat(ticks);
        let rest = "┄".repeat(length.saturating_sub(ticks));
        self.line(area, Line::from(vec![filled.fg(color), rest.fg(EDGE)]));
    }

    fn backdrop(&mut self, area: Rect) {
        self.targets.0.clear();
        self.frame
            .buffer_mut()
            .set_style(area, ratatui::style::Style::new().fg(EDGE).bg(BG));
    }
}

pub(super) fn render(frame: &mut Frame, app: &App, targets: &mut Targets) {
    targets.0.clear();
    let lang = app.lang;
    let area = frame.area();
    frame.render_widget(Block::new().bg(BG).fg(TEXT), area);
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        let msg = lang.t(
            "请放大终端至 54×17\nCtrl+C 退出",
            "Resize to 54×17\nCtrl+C Quit",
        );
        frame.render_widget(
            Paragraph::new(msg).centered().fg(GOLD),
            centered(area, 36, 2),
        );
        return;
    }
    let mut ui = Ui {
        frame,
        lang,
        targets,
    };
    let canvas = centered(area, 136, 36);
    let page = inset(canvas, if canvas.width >= 72 { 1 } else { 0 }, 0);
    let top = if page.height >= 22 { 2 } else { 1 };
    let body = Rect::new(page.x, page.y + top, page.width, page.height - top - 2);
    header(&mut ui, row(page, 0), app);
    if let Some(picker) = &app.picker {
        files::draw(&mut ui, body, picker);
    } else if let Some(current) = &app.current {
        dashboard::draw(&mut ui, body, app, current);
    } else {
        welcome::draw(&mut ui, body, app);
    }
    footer(&mut ui, row(page, page.height - 1), app);
    if let Some(notice) = &app.notice {
        let (s, color) = match notice {
            Notice::Failed(e) => (e.message(lang), RED),
            Notice::BaselineFailed(e) => (
                format!("{} · {}", lang.t("基准", "Baseline"), e.message(lang)),
                RED,
            ),
            Notice::Reloaded => (lang.t("已重新读取", "Reloaded").to_owned(), GREEN),
            Notice::Sample => (
                lang.t(
                    "示例数据，按 O 打开文件",
                    "Sample data. Press O to open a file",
                )
                .to_owned(),
                GOLD,
            ),
            Notice::Duplicate => (
                lang.t(
                    "已选为当前摘要，请另选一份作为基准",
                    "Already selected. Choose a different baseline.",
                )
                .into(),
                GOLD,
            ),
            Notice::NeedPath => (
                lang.t("请输入文件或目录路径", "Enter a file or folder path")
                    .into(),
                GOLD,
            ),
            Notice::BadPaste => (
                lang.t(
                    "输入过长或包含换行，请只填一个路径",
                    "Too long or multiline. Enter one path.",
                )
                .into(),
                GOLD,
            ),
            Notice::Removed => {
                ui.bind(row(page, page.height - 2), KeyCode::Char('u'));
                (
                    lang.t("已移除基准    U 撤销", "Baseline removed    U Undo")
                        .into(),
                    GOLD,
                )
            }
            Notice::Restored => (lang.t("已恢复基准摘要", "Baseline restored").into(), GREEN),
            Notice::AtHome => (
                lang.t(
                    "已在首页，选中「退出」或按 Q 退出",
                    "Already home. Select Quit or press Q to exit.",
                )
                .into(),
                MUTED,
            ),
        };
        ui.center(row(page, page.height - 2), s.fg(color).bold());
    }
    if app.help {
        ui.backdrop(canvas);
        welcome::help(&mut ui, canvas);
    } else if app.detail {
        ui.backdrop(canvas);
        dashboard::inspect(&mut ui, canvas, app);
    } else if let Some(index) = app.menu {
        ui.backdrop(canvas);
        welcome::actions(&mut ui, canvas, app, index);
    }
    if app.light {
        apply_light_theme(ui.frame);
    }
}

fn header(ui: &mut Ui, area: Rect, app: &App) {
    use KeyCode::*;
    let t = |zh, en| app.lang.t(zh, en);
    let compact = area.width < 74;
    let typing = app.picker.as_ref().is_some_and(Picker::typing);
    let switching = if typing {
        t("F2  English", "F2  中文")
    } else {
        t("L  English", "L  中文")
    };
    let switch = tail(area, switching.width() as u16 + 1);
    ui.line(switch, switching.fg(MUTED).bold());
    ui.bind(switch, F(2));
    if !typing
        && !Colored::ansi_color_disabled_memoized()
        && (area.width >= 68 || (app.current.is_none() && app.picker.is_none()))
    {
        let theme = slice(area, switch.x - area.x - if compact { 10 } else { 21 }, 10);
        let label = if app.light {
            t("T  深色", "T  Dark")
        } else {
            t("T  浅色", "T  Light")
        };
        ui.line(theme, label.fg(MUTED));
        ui.bind(theme, Char('t'));
    }
    if !typing && !compact {
        let help = slice(area, switch.x - area.x - 10, 9);
        ui.line(help, t("?  帮助", "?  Help").fg(MUTED));
        ui.bind(help, Char('?'));
    }
    let brand = Line::from(vec![
        " ▂▄".fg(CYAN),
        "▆".fg(BLUE),
        "█ ".fg(VIOLET),
        "Rfuzz".fg(TEXT).bold(),
    ]);
    if let Some(p) = &app.picker {
        ui.line(area, brand);
        ui.line(
            slice(area, 14, 26),
            match p.purpose {
                Purpose::Open => t("打开摘要", "Open a summary").fg(CYAN),
                Purpose::Current => t("1/2  选择当前摘要", "1/2  Choose current file").fg(CYAN),
                Purpose::Second { .. } => {
                    t("2/2  选择基准摘要", "2/2  Choose a baseline").fg(VIOLET)
                }
                Purpose::Baseline(_) => t("选择基准摘要", "Choose a baseline").fg(VIOLET),
            }
            .bold(),
        );
    } else if app.current.is_some() {
        ui.line(area, brand);
        ui.bind(slice(area, 0, 12), Esc);
        let mut x = if compact { 12 } else { 16 };
        for (i, label) in [t("1 概览", "1 Overview"), t("2 错误分类", "2 Errors")]
            .iter()
            .enumerate()
        {
            let w = label.width() as u16 + 3;
            let tab = slice(area, x, w);
            let text = if app.errors_tab == (i == 1) {
                format!("› {label} ").fg(BG).bg(BLUE).bold()
            } else {
                format!("  {label} ").fg(MUTED)
            };
            ui.line(tab, text);
            ui.bind(tab, Char(if i == 0 { '1' } else { '2' }));
            x += w + 1;
        }
        if area.width >= 104 {
            ui.line(
                slice(area, switch.x - area.x - 37, 14),
                t("● 本地只读", "● Read only").fg(CYAN),
            );
        }
    } else {
        ui.line(area, brand);
        if area.width >= 66 {
            ui.line(
                slice(area, 15, 18),
                t("● 本地只读", "● Read only").fg(GREEN),
            );
        }
    }
}

fn footer(ui: &mut Ui, area: Rect, app: &App) {
    use KeyCode::*;
    let t = |zh, en| app.lang.t(zh, en);
    let mut keys: Vec<(&str, &str, KeyCode)> = Vec::new();
    if let Some(p) = &app.picker {
        let primary = if p.input.is_none() && p.len() == 0 {
            if p.filter.is_some() {
                t("清空", "Clear")
            } else {
                t("路径", "Path")
            }
        } else if p.input.is_none() && p.entry(p.selected).is_some_and(|item| item.is_dir) {
            t("进入", "Folder")
        } else {
            match p.purpose {
                Purpose::Current => t("下一步", "Next"),
                Purpose::Second { .. } | Purpose::Baseline(_) => t("对比", "Compare"),
                Purpose::Open => t("打开", "Open"),
            }
        };
        keys.push(("Enter", primary, Enter));
        if p.typing() {
            if p.filter.is_some() && p.len() > 0 {
                keys.push(("↑↓", t("选择", "Move"), Down));
            }
            if p.input.is_some() || p.len() > 0 {
                keys.push(("^U", t("清空", "Clear"), Char('\u{15}')));
            }
            keys.push(("Esc", t("取消", "Cancel"), Esc));
        } else {
            if p.len() > 0 {
                if area.width >= 65 {
                    keys.push(("↑↓", t("选择", "Move"), Down));
                }
                keys.extend([
                    ("/", t("筛选", "Filter"), Char('/')),
                    ("P", t("输入路径", "Type path"), Char('p')),
                ]);
            } else {
                keys.push(("←", t("上级", "Up"), Left));
                keys.push(("R", t("刷新", "Reload"), Char('r')));
            }
            let back = if matches!(p.purpose, Purpose::Second { .. }) && area.width >= 64 {
                t("上一步", "Previous")
            } else {
                t("返回", "Back")
            };
            keys.push(("Esc", back, Esc));
        }
    } else if app.current.is_some() {
        if area.width >= 66 {
            keys.push(("↑↓", t("指标", "Move"), Down));
        }
        keys.extend([
            ("Enter", t("详情", "Inspect"), Enter),
            (
                t("空格", "Space"),
                if area.width >= 66 {
                    t("更多操作", "Actions")
                } else {
                    t("操作", "Menu")
                },
                Char(' '),
            ),
            ("Esc", t("首页", "Home"), Esc),
            ("Q", t("退出", "Quit"), Char('q')),
        ]);
    } else {
        keys.extend([
            ("↑↓", t("选择", "Move"), Down),
            ("Enter", t("确认", "Select"), Enter),
            (
                "P",
                if area.width >= 64 {
                    t("输入路径", "Type path")
                } else {
                    t("路径", "Path")
                },
                Char('p'),
            ),
            ("?", t("帮助", "Help"), Char('?')),
            ("Q", t("退出", "Quit"), Char('q')),
        ]);
    }
    let width = |key: &str, label: &str| (key.width() + label.width() + 3) as u16;
    let total: u16 = keys.iter().map(|(key, label, _)| width(key, label)).sum();
    let gap = ((area.width.saturating_sub(total)) / (keys.len() as u16 - 1)).min(4);
    let mut x = (area
        .width
        .saturating_sub(total + gap * (keys.len() as u16 - 1)))
        / 2;
    for (key, label, code) in keys {
        let w = width(key, label);
        let slot = slice(area, x, w);
        ui.line(
            slot,
            Line::from(vec![
                format!(" {key} ").bg(LIFT).fg(BLUE).bold(),
                format!(" {label}").fg(TEXT),
            ]),
        );
        ui.bind(slot, code);
        if key == "↑↓" {
            ui.bind(slice(slot, 0, 2), Up);
        }
        x += w + gap;
    }
}
