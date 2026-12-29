use std::path::Path;

use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::app::{App, Notice};
use super::picker::Picker;
use super::report::{Report, Source, Summary};
use super::Lang;

const BG: Color = Color::Rgb(14, 22, 34);
const PANEL: Color = Color::Rgb(23, 36, 52);
const TEXT: Color = Color::Rgb(232, 239, 248);
const MUTED: Color = Color::Rgb(156, 178, 202);
const MINT: Color = Color::Rgb(104, 228, 200);
const AMBER: Color = Color::Rgb(255, 190, 112);
const MIN_WIDTH: u16 = 54;
const MIN_HEIGHT: u16 = 17;

fn row(area: Rect, n: u16) -> Rect {
    Rect::new(area.x, area.y + n, area.width, 1)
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

fn line<'a>(frame: &mut Frame, area: Rect, text: impl Into<Line<'a>>) {
    let text = text.into();
    let style = text.style;
    frame.render_widget(Paragraph::new(text).style(style), area);
}

fn bar(frame: &mut Frame, area: Rect, left: Line, right: Line) {
    frame.render_widget(Block::default().bg(PANEL), area);
    if left.width() + right.width() < area.width as usize {
        frame.render_widget(Paragraph::new(right).right_aligned(), area);
    }
    line(frame, area, left);
}

pub(super) fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let lang = app.lang;
    let t = |zh, en| lang.t(zh, en);
    frame.render_widget(Block::default().bg(BG).fg(TEXT), area);
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        let msg = t(
            "请放大终端至 54×17\nCtrl+C 退出",
            "Resize to 54×17\nCtrl+C Quit",
        );
        frame.render_widget(
            Paragraph::new(msg).centered().fg(AMBER),
            centered(area, 36, 2),
        );
        return;
    }
    let canvas = centered(area, 108, 30);
    let width = canvas.width;
    let mode = if width < 62 {
        t("只读   ", "Read only   ")
    } else {
        t("离线只读    ", "Offline · read only    ")
    };
    let switch = if app.picker.as_ref().is_some_and(|p| p.input.is_some()) {
        t("F2  English  ", "F2  中文  ")
    } else {
        t("L  English  ", "L  中文  ")
    };
    bar(
        frame,
        row(canvas, 0),
        Line::from(vec![
            "  Rfuzz  ".fg(MINT).bold(),
            t("运行摘要", "Run summaries").bold(),
        ]),
        Line::from(vec![mode.fg(MUTED), switch.fg(MINT)]),
    );
    let body = Rect::new(canvas.x + 2, canvas.y + 2, width - 4, canvas.height - 4);
    let footer = if app.help {
        help(frame, body, lang);
        t(
            "  Esc 返回    L 切换语言    Q 退出",
            "  Esc Back    L Language    Q Quit",
        )
    } else if let Some(p) = &app.picker {
        picker(frame, body, p, lang);
        if p.input.is_some() {
            t(
                "  Enter 打开    Ctrl+U 清空    Esc 取消",
                "  Enter Open    Ctrl+U Clear    Esc Cancel",
            )
        } else {
            t(
                "  ↑↓ 选择   Enter 打开   ← 上级   P 路径   Esc 返回",
                "  ↑↓ Move   Enter Open   ← Up   P Path   Esc Back",
            )
        }
    } else if let Some(report) = &app.current {
        dashboard(frame, body, app, report);
        if width >= 80 {
            t(
                "  Tab 切换    O 打开    C 对比    R 刷新    ? 帮助    Esc 首页    Q 退出",
                "  Tab Switch    O Open    C Compare    R Reload    ? Help    Esc Home    Q Quit",
            )
        } else {
            t(
                "  Tab 切换   O 打开   C 对比   ? 帮助   Q 退出",
                "  Tab Switch   O Open   C Compare   ? Help   Q Quit",
            )
        }
    } else {
        home(frame, body, app);
        t(
            "  ↑↓ 选择    Enter 确认    ? 帮助    Q 退出",
            "  ↑↓ Move    Enter Select    ? Help    Q Quit",
        )
    };
    if !app.help {
        let status = row(canvas, canvas.height - 2);
        match &app.notice {
            Some(Notice::Failed(e)) => {
                line(frame, status, format!("  ! {}", e.message(lang)).fg(AMBER))
            }
            Some(Notice::BaselineFailed(e)) => {
                let which = t("基准", "Baseline");
                line(
                    frame,
                    status,
                    format!("  ! {which} · {}", e.message(lang)).fg(AMBER),
                )
            }
            Some(Notice::Reloaded) => line(frame, status, t("  已重新读取", "  Reloaded").fg(MINT)),
            Some(Notice::Sample) => line(
                frame,
                status,
                t(
                    "  示例数据，按 O 打开文件",
                    "  Sample data. Press O to open a file",
                )
                .fg(AMBER),
            ),
            None => {}
        }
    }
    line(
        frame,
        row(canvas, canvas.height - 1),
        Line::from(footer).bg(PANEL).fg(TEXT),
    );
}

fn home(frame: &mut Frame, area: Rect, app: &App) {
    let t = |zh, en| app.lang.t(zh, en);
    let card = centered(area, 62, 13);
    line(
        frame,
        row(card, 0),
        t("查看运行摘要", "Review a run").bold().fg(MINT),
    );
    line(
        frame,
        row(card, 2),
        t(
            "打开本地 JSON 摘要，或用示例体验两次运行的对比。",
            "Open a local JSON summary or try the demo.",
        )
        .fg(MUTED),
    );
    let items = [
        ("O", t("打开摘要", "Open a summary")),
        ("D", t("查看示例对比", "Try a comparison")),
        ("?", t("快捷键帮助", "Keyboard shortcuts")),
        ("Q", t("退出", "Quit")),
    ];
    for (i, (key, label)) in items.iter().enumerate() {
        let selected = i == app.home_index;
        let style = if selected {
            Style::new().bg(MINT).fg(BG).bold()
        } else {
            Style::new().bg(PANEL).fg(TEXT)
        };
        let prefix = if selected { "  ›  " } else { "     " };
        let text = format!("{prefix}{key}    {label}");
        line(
            frame,
            row(card, 4 + i as u16 * 2),
            Line::from(text).style(style),
        );
    }
}

fn help(frame: &mut Frame, area: Rect, lang: Lang) {
    let t = |zh, en| lang.t(zh, en);
    let card = centered(area, 72, 13);
    line(
        frame,
        row(card, 0),
        t("快捷键", "Keyboard shortcuts").bold().fg(MINT),
    );
    let entries = [
        (
            "O",
            t("打开文件，清除原对比", "Open a file and clear comparison"),
        ),
        (
            "P",
            t(
                "在文件列表内输入或粘贴路径",
                "Type or paste a path in the picker",
            ),
        ),
        (
            "C",
            t(
                "选择基准文件，变化 = 当前 − 基准",
                "Compare. Change = current − baseline",
            ),
        ),
        (
            "S / X",
            t("交换文件 / 移除基准", "Swap files / remove baseline"),
        ),
        (
            "Tab / 1 / 2",
            t("切换概览和错误分类", "Overview / error categories"),
        ),
        (
            "R",
            t("重新读取摘要或文件列表", "Reload summaries or folder"),
        ),
        (
            "L / F2",
            t("切换语言，输入路径时用 F2", "Language. Use F2 while typing"),
        ),
        ("Esc", t("取消或返回上一级", "Cancel or go back")),
        ("Q / Ctrl+C", t("退出", "Quit")),
    ];
    for (i, (keys, label)) in entries.into_iter().enumerate() {
        line(
            frame,
            row(card, 2 + i as u16),
            Line::from(vec![format!("{keys:<14}").fg(MINT), label.into()]),
        );
    }
    line(
        frame,
        row(card, 12),
        t(
            "仅查看本地摘要，不读取关联日志。",
            "Only summary files are read.",
        )
        .fg(MUTED),
    );
}

// Avoid terminal controls and visual reordering from untrusted file names.
fn safe_tail(text: &str, width: usize) -> String {
    let clean: String = text.chars().map(|c| {
        if c.is_control() || matches!(c, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            '�'
        } else { c }
    }).collect();
    if clean.width() <= width {
        return clean;
    }
    let mut space = width.saturating_sub(1);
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
    safe_tail(&path.to_string_lossy(), width as usize)
}

fn picker(frame: &mut Frame, area: Rect, p: &Picker, lang: Lang) {
    let t = |zh, en| lang.t(zh, en);
    let title = if p.baseline {
        t("选择基准摘要", "Choose a baseline")
    } else {
        t("打开摘要", "Open a summary")
    };
    let count = if p.truncated {
        t("列表已截断，按 P", "Partial list · P for path").to_owned()
    } else {
        format!(
            "{} / {}",
            (p.selected + 1).min(p.entries.len()),
            p.entries.len()
        )
    };
    bar(
        frame,
        row(area, 0),
        title.fg(MINT).bold().into(),
        count.fg(MUTED).into(),
    );
    line(
        frame,
        row(area, 1),
        path_label(&p.dir, area.width).fg(MUTED),
    );
    if let Some(text) = &p.input {
        line(
            frame,
            row(area, 4),
            t("输入文件或目录路径", "Enter a file or folder path").bold(),
        );
        let shown = safe_tail(text, area.width as usize - 4);
        let pos = area.x + 2 + shown.width() as u16;
        line(
            frame,
            row(area, 6),
            Line::from(format!("> {shown}")).bg(PANEL).fg(MINT),
        );
        frame.set_cursor_position((pos, area.y + 6));
        line(
            frame,
            row(area, 8),
            t(
                "相对路径从上面的目录开始。",
                "Relative paths start in the folder above.",
            )
            .fg(MUTED),
        );
        return;
    }
    if p.entries.is_empty() {
        line(
            frame,
            row(area, 4),
            t(
                "没有 JSON 文件或子目录，按 P 输入路径。",
                "No JSON files or folders. Press P for a path.",
            )
            .fg(MUTED),
        );
    }
    let height = area.height as usize - 3;
    let first = p
        .selected
        .saturating_sub(height / 2)
        .min(p.entries.len().saturating_sub(height));
    for (i, entry) in p.entries.iter().enumerate().skip(first).take(height) {
        let label = entry.path.file_name().unwrap_or_default().to_string_lossy();
        let name = safe_tail(&label, area.width as usize - 10);
        let kind = if entry.is_dir {
            t("目录", "DIR ")
        } else {
            "JSON"
        };
        let (mark, style) = if i == p.selected {
            ("›", Style::new().bg(MINT).fg(BG).bold())
        } else {
            (
                " ",
                Style::new().fg(if entry.is_dir { MUTED } else { TEXT }),
            )
        };
        let text = format!(" {mark} {kind}  {name}");
        line(
            frame,
            row(area, 3 + (i - first) as u16),
            Line::from(text).style(style),
        );
    }
}

fn dashboard(frame: &mut Frame, area: Rect, app: &App, current: &Report) {
    let t = |zh, en| app.lang.t(zh, en);
    let tab = |label: &'static str, active| {
        if active {
            label.bg(MINT).fg(BG).bold().underlined()
        } else {
            label.fg(MUTED)
        }
    };
    let tabs = Line::from(vec![
        tab(t(" 1 概览 ", " 1 Overview "), !app.errors_tab),
        tab(t(" 2 错误分类 ", " 2 Errors "), app.errors_tab),
    ]);
    let hint = if app.baseline.is_some() {
        t("S 交换   X 移除基准", "S Swap   X Clear")
    } else {
        t("C 选择基准", "C Add baseline")
    };
    bar(frame, row(area, 0), tabs, hint.fg(MUTED).into());
    let source = |label: &'static str, report: &Report| {
        let name = match &report.source {
            Source::File(path) => path_label(path, area.width - 11).fg(TEXT),
            Source::ExampleA => t("示例 A", "Sample A").fg(AMBER),
            Source::ExampleB => t("示例 B", "Sample B").fg(AMBER),
        };
        Line::from(vec![label.fg(MUTED), name])
    };
    line(
        frame,
        row(area, 1),
        source(t("当前   ", "Current   "), current),
    );
    if let Some(old) = &app.baseline {
        line(frame, row(area, 2), source(t("基准   ", "Baseline  "), old));
    }
    let start = if area.height >= 16 { 5 } else { 3 };
    let baseline = app.baseline.as_ref().map(|r| &r.summary);
    let summary = &current.summary;
    let metrics = rows(summary, app.lang, app.errors_tab);
    let other = baseline.map(|s| rows(s, app.lang, app.errors_tab));
    let largest = metrics
        .iter()
        .filter_map(|(_, n)| *n)
        .max()
        .unwrap_or_default()
        .max(1);
    let col = (area.width - 16) / 3;
    let label = if app.errors_tab {
        t("错误类型", "Category")
    } else {
        t("统计项", "Metric")
    };
    line(
        frame,
        row(area, start),
        Line::from(label).fg(MUTED).bg(PANEL),
    );
    let column = |y, idx| Rect::new(area.right() - col * (3 - idx), area.y + y, col, 1);
    let headers = if baseline.is_some() {
        [
            t("当前", "Current"),
            t("基准", "Baseline"),
            t("变化", "Change"),
        ]
    } else {
        [t("数量", "Count"), "", t("相对大小", "Relative")]
    };
    for (i, title) in headers.iter().enumerate() {
        frame.render_widget(
            Paragraph::new(*title).right_aligned().fg(MUTED),
            column(start, i as u16),
        );
    }
    for (i, (label, value)) in metrics.into_iter().enumerate() {
        let y = start + 1 + i as u16;
        line(
            frame,
            row(area, y),
            Line::from(label).bg(if i % 2 == 1 { PANEL } else { BG }),
        );
        let number = |v: Option<u64>| {
            v.map_or_else(|| "—".to_owned(), |n| format_number(n.into(), col, false))
        };
        frame.render_widget(
            Paragraph::new(number(value)).right_aligned().fg(MINT),
            column(y, 0),
        );
        if let Some(old) = &other {
            let previous = old[i].1;
            let delta = match (value, previous) {
                (Some(a), Some(b)) => format_number(i128::from(a) - i128::from(b), col, true),
                _ => "—".to_owned(),
            };
            frame.render_widget(
                Paragraph::new(number(previous)).right_aligned(),
                column(y, 1),
            );
            frame.render_widget(
                Paragraph::new(delta).right_aligned().fg(MUTED),
                column(y, 2),
            );
        } else if let Some(n) = value {
            let length = (n as u128 * (col * 2 - 2) as u128 / largest as u128) as usize;
            let rect = Rect::new(column(y, 1).x + 2, area.y + y, col * 2 - 2, 1);
            line(frame, rect, "━".repeat(length).fg(MINT));
        }
    }
    if area.height >= 19 {
        let y = area.height - 5;
        let title = if app.errors_tab {
            t("错误数 / 请求数", "Errors / requests")
        } else {
            t("已完成 / 总计", "Completed / total")
        };
        line(frame, row(area, y), title.fg(MUTED));
        let ratio = |s: &Summary| {
            if app.errors_tab {
                (s.errors, s.requests)
            } else {
                (s.completed, s.total)
            }
        };
        let (value, total) = ratio(summary);
        proportion(
            frame,
            row(area, y + 1),
            t("当前", "Current"),
            value,
            total,
            MINT,
        );
        if let Some(old) = baseline {
            let (value, total) = ratio(old);
            proportion(
                frame,
                row(area, y + 2),
                t("基准", "Baseline"),
                value,
                total,
                MUTED,
            );
        }
    }
    if area.height >= 16 {
        let note = if app.errors_tab
            && (summary.error_counts.is_none()
                || baseline.is_some_and(|s| s.error_counts.is_none()))
        {
            t(
                "— 表示摘要未记录错误分类",
                "— means the breakdown is unavailable",
            )
        } else if baseline.is_some() {
            t("变化 = 当前 − 基准", "Change = current − baseline")
        } else {
            t(
                "条形长度按本页最大值计算",
                "Bars are scaled to the largest value on this tab",
            )
        };
        line(frame, row(area, area.height - 1), note.fg(MUTED));
    }
}

fn proportion(frame: &mut Frame, area: Rect, label: &str, value: u64, total: u64, color: Color) {
    line(frame, area, label.fg(color));
    if total == 0 || value > total {
        frame.render_widget(Paragraph::new("—").right_aligned().fg(MUTED), area);
        return;
    }
    let width = area.width as usize - 19;
    let filled = (value as u128 * width as u128 / total as u128) as usize;
    let bar = Line::from(vec![
        "━".repeat(filled).fg(color),
        "─".repeat(width - filled).fg(MUTED),
    ]);
    line(frame, Rect::new(area.x + 10, area.y, width as u16, 1), bar);
    let pct = format!("{:.1}%", 100.0 * value as f64 / total as f64);
    frame.render_widget(Paragraph::new(pct).right_aligned().fg(color), area);
}

fn rows(s: &Summary, lang: Lang, errors: bool) -> Vec<(&'static str, Option<u64>)> {
    let t = |zh, en| lang.t(zh, en);
    if errors {
        let e = s.error_counts.as_ref();
        vec![
            (t("超时", "Timeout"), e.map(|n| n.timeout)),
            ("DNS", e.map(|n| n.dns)),
            (t("连接", "Connection"), e.map(|n| n.connect)),
            ("TLS", e.map(|n| n.tls)),
            (t("重定向", "Redirect"), e.map(|n| n.redirect)),
            (
                t("文件描述符", "File descriptor"),
                e.map(|n| n.file_descriptor),
            ),
            (t("请求", "Request"), e.map(|n| n.request)),
            (t("其他", "Other"), e.map(|n| n.other)),
        ]
    } else {
        vec![
            (t("总计", "Total"), Some(s.total)),
            (t("已完成", "Completed"), Some(s.completed)),
            (t("请求数", "Requests"), Some(s.requests)),
            (t("匹配", "Matched"), Some(s.matched)),
            (t("已过滤", "Filtered"), Some(s.filtered)),
            (t("错误", "Errors"), Some(s.errors)),
            (t("已跳过", "Skipped"), Some(s.skipped)),
        ]
    }
}

fn format_number(n: i128, width: u16, signed: bool) -> String {
    let sign = if signed && n > 0 { "+" } else { "" };
    let exact = format!("{sign}{n}");
    if exact.len() < width as usize {
        exact
    } else {
        format!("~{sign}{:.3e}", n as f64)
    }
}
