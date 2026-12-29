use super::*;

type Metric = (&'static str, Option<u64>);
const PATTERNS: [&str; 3] = ["▓", "▒", "░"];

fn metrics(s: &Summary, l: Lang, errors: bool) -> Vec<Metric> {
    let t = |zh, en| l.t(zh, en);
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

fn meaning(l: Lang, errors: bool, index: usize) -> &'static str {
    let t = |zh, en| l.t(zh, en);
    if errors {
        [
            t("等待响应超时。", "The response took too long."),
            t("无法解析域名。", "A name could not be resolved."),
            t("未能建立连接。", "The connection could not be established."),
            t("安全连接协商失败。", "TLS negotiation failed."),
            t("处理重定向时出错。", "A redirect could not be followed."),
            t(
                "系统文件描述符不足。",
                "The system ran out of file descriptors.",
            ),
            t(
                "请求处理过程中发生错误。",
                "An error occurred while handling the request.",
            ),
            t(
                "未归入上述类别的错误。",
                "Errors outside the listed categories.",
            ),
        ][index]
    } else {
        [
            t(
                "本次运行计划处理的项目总数。",
                "Items planned for this run.",
            ),
            t(
                "运行结束时已处理的项目数。",
                "Items processed by the end of the run.",
            ),
            t("摘要记录的请求总数。", "Requests recorded in the summary."),
            t(
                "符合记录条件的结果数。",
                "Results that met the reporting criteria.",
            ),
            t(
                "未计入匹配或错误的请求数。",
                "Requests counted as neither matches nor errors.",
            ),
            t("运行中记录的请求错误数。", "Request errors in this run."),
            t("本次运行跳过的项目数。", "Items skipped during the run."),
        ][index]
    }
}

pub(super) fn draw(ui: &mut Ui, area: Rect, app: &App, current: &Report) {
    let l = app.lang;
    let old = app.baseline.as_ref();
    let h = area.height;
    let sources_h = match h {
        0..=14 => 2,
        15 => 4,
        16..=21 => 5,
        _ => 6,
    };
    let gap = u16::from(h >= 23);
    let mix_h = if h >= 20 && area.width >= 66 {
        if h >= 25 {
            5
        } else {
            4
        }
    } else {
        0
    };
    let top = Rect::new(area.x, area.y, area.width, sources_h);
    if let Some(b) = old {
        if sources_h == 2 {
            source(ui, row(top, 0), current, false, app.errors_tab);
            source(ui, row(top, 1), b, true, app.errors_tab);
        } else {
            let w = (top.width - 1) / 2;
            source(ui, slice(top, 0, w), current, false, app.errors_tab);
            source(
                ui,
                slice(top, w + 1, top.width - w - 1),
                b,
                true,
                app.errors_tab,
            );
        }
    } else {
        source(ui, top, current, false, app.errors_tab);
    }
    let body = Rect::new(
        area.x,
        top.bottom() + gap,
        area.width,
        h - sources_h - gap * 2 - mix_h,
    );
    let rows = metrics(&current.summary, l, app.errors_tab);
    let previous = old.map(|r| metrics(&r.summary, l, app.errors_tab));
    let selected = app.selected_metric();
    let focus = rows[selected];
    let missing = app.errors_tab
        && (current.summary.error_counts.is_none()
            || old.is_some_and(|r| r.summary.error_counts.is_none()));
    if body.width >= 74 {
        let w = (body.width * 59 / 100).max(45);
        table(
            ui,
            slice(body, 0, w),
            app,
            &rows,
            previous.as_deref(),
            false,
        );
        let metrics_box = slice(body, w + 1, body.width - w - 1);
        detail(
            ui,
            metrics_box,
            app,
            focus,
            previous.as_ref().and_then(|v| v[selected].1),
            missing,
        );
    } else {
        table(ui, body, app, &rows, previous.as_deref(), missing);
    }
    if mix_h > 0 {
        let rect = Rect::new(area.x, area.bottom() - mix_h, area.width, mix_h);
        distribution(
            ui,
            rect,
            &current.summary,
            old.map(|r| &r.summary),
            app.errors_tab,
        );
    }
}

fn source(ui: &mut Ui, area: Rect, r: &Report, base: bool, errors: bool) {
    let lang = ui.lang;
    let t = |zh, en| lang.t(zh, en);
    let (id, title, color) = if base {
        ("B", t("基准", "Baseline"), VIOLET)
    } else {
        ("A", t("当前", "Current"), CYAN)
    };
    let s = &r.summary;
    let (caption, value, total) = if errors {
        (t("错误率", "Error rate"), s.errors, s.requests)
    } else {
        (t("完成率", "Complete"), s.completed, s.total)
    };
    let label = pct(value, total);
    let filename = |width| match &r.source {
        Source::File(p) => name(p, width),
        Source::ExampleA => t("示例 A", "Sample A").to_owned(),
        Source::ExampleB => t("示例 B", "Sample B").to_owned(),
    };
    if area.height <= 2 {
        let r = row(area, 0);
        ui.line(
            r,
            Line::from(vec![
                format!(" {id} ").fg(BG).bg(color).bold(),
                format!("  {}", filename(area.width - 27)).fg(TEXT),
            ]),
        );
        ui.right(r, format!("{caption}  {label} ").fg(color));
        if area.height == 2 {
            ui.meter(row(area, 1), value, total, color);
        }
        return;
    }
    let content = ui.panel(area, &format!("{id}  {title}"), color, false);
    let badge = if caption.width() + label.width() + title.width() + 14 > area.width as usize {
        format!(" {label} ")
    } else {
        format!(" {caption}  {label} ")
    };
    ui.right(
        inset(row(area, 0), 2, 0),
        badge.fg(color).bg(SURFACE).bold(),
    );
    let first = row(content, 0);
    ui.line(first, filename(content.width).fg(TEXT).bold());
    if content.height >= 4 {
        let sub = match &r.source {
            Source::File(path) => path
                .parent()
                .map_or_else(String::new, |p| path_label(p, content.width)),
            _ => t("内置示例", "Built-in example").to_owned(),
        };
        ui.line(row(content, 1), sub.fg(MUTED));
    }
    if content.height >= 3 {
        let info = row(content, content.height - 2);
        let n = number(value.into(), 9, false);
        let max = number(total.into(), 9, false);
        let count = format!("{n} / {max}");
        let text = if errors {
            t("错误 / 请求", "Errors / requests")
        } else {
            t("已完成", "Completed")
        };
        if count.width() + text.width() + 1 < info.width as usize {
            ui.line(info, text.fg(MUTED));
        }
        ui.right(info, count.fg(color));
    }
    ui.meter(row(content, content.height - 1), value, total, color);
}

fn change_color(errors: bool, index: usize, diff: i128) -> Color {
    if diff == 0 {
        MUTED
    } else if errors || index == 5 {
        if diff < 0 {
            GREEN
        } else {
            RED
        }
    } else {
        TEXT
    }
}

fn table(
    ui: &mut Ui,
    area: Rect,
    app: &App,
    rows: &[Metric],
    old: Option<&[Metric]>,
    missing: bool,
) {
    let lang = ui.lang;
    let t = |zh, en| lang.t(zh, en);
    let title = if app.errors_tab {
        t("错误分类", "Error categories")
    } else if old.is_some() {
        t("指标对比", "Comparison")
    } else {
        t("运行概览", "Overview")
    };
    let inner = ui.panel(area, title, BLUE, true);
    let cursor = app.selected_metric();
    let hint = format!(" ↑↓  {} / {} ", cursor + 1, rows.len());
    let nav = tail(inset(row(area, 0), 2, 0), hint.width() as u16);
    ui.right(nav, hint.fg(BLUE).bg(SURFACE));
    ui.bind(slice(nav, 0, 2), KeyCode::Up);
    ui.bind(slice(nav, 2, 2), KeyCode::Down);
    let name_w = if app.errors_tab && lang == Lang::En {
        18
    } else {
        13
    };
    let col = (inner.width - name_w) / 3;
    let right = |r: Rect, i: u16| slice(r, r.width - col * (3 - i), col);
    let head = row(inner, 0);
    ui.line(head, t("   指标", "   Metric").fg(MUTED));
    if old.is_some() {
        ui.right(right(head, 0), "A".fg(CYAN).bold());
        ui.right(right(head, 1), "B".fg(VIOLET).bold());
        ui.right(right(head, 2), t("变化", "Change").fg(MUTED));
    } else {
        ui.right(right(head, 0), t("数量", "Count").fg(CYAN));
        ui.right(tail(head, col * 2), t("相对大小", "Relative").fg(MUTED));
    }
    let max = rows.iter().filter_map(|(_, n)| *n).max().unwrap_or(0);
    let room = inner.height - 1;
    let count = rows.len() as u16;
    let step = if room >= count * 2 { 2 } else { 1 };
    let start = 1 + (room.saturating_sub(count * step) / 2).min(2);
    for (i, (name, value)) in rows.iter().enumerate() {
        let selected = cursor == i;
        let r = row(inner, start + i as u16 * step);
        let area = Rect::new(r.x - 1, r.y, r.width + 2, 1);
        ui.targets.0.push((area, Target::Metric(i)));
        if selected {
            ui.paint(area, HILITE);
            ui.line(
                area,
                Line::from(vec!["▌ › ".fg(CYAN).bold(), name.fg(TEXT).bold()]),
            );
        } else {
            ui.line(
                r,
                format!("   {name}").fg(if value == &Some(0) { MUTED } else { TEXT }),
            );
        }
        let fmt =
            |v: Option<u64>| v.map_or_else(|| "—".to_owned(), |n| number(n.into(), col - 1, false));
        ui.right(right(r, 0), fmt(*value).fg(CYAN));
        if let Some(other) = old {
            let b = other[i].1;
            ui.right(right(r, 1), fmt(b).fg(VIOLET));
            let delta = match (*value, b) {
                (Some(a), Some(b)) => {
                    let diff = i128::from(a) - i128::from(b);
                    number(diff, col - 1, true).fg(change_color(app.errors_tab, i, diff))
                }
                _ => "—".to_string().fg(MUTED),
            };
            ui.right(right(r, 2), delta);
        } else if let Some(n) = value {
            let bar = tail(r, col * 2 - 2);
            ui.meter(bar, *n, max, if selected { CYAN } else { BLUE });
        }
    }
    let note = if missing {
        t("未记录错误分类", "breakdown is unavailable")
    } else if old.is_some() {
        t("变化 = A − B", "Change = A − B")
    } else {
        t("按页内最大值缩放", "Scaled to largest count")
    };
    let foot = inset(row(area, area.height - 1), 2, 0);
    let open = t(" Enter 详情 ", " Enter Inspect ");
    ui.line(foot, open.fg(BLUE).bg(SURFACE));
    ui.bind(slice(foot, 0, open.width() as u16), KeyCode::Enter);
    if note.width() + open.width() + 2 < inner.width as usize {
        ui.right(foot, format!(" {note} ").fg(MUTED).bg(SURFACE));
    }
}

fn detail(
    ui: &mut Ui,
    area: Rect,
    app: &App,
    metric: Metric,
    previous: Option<u64>,
    missing: bool,
) {
    let selected = app.selected_metric();
    let lang = app.lang;
    let t = |zh, en| lang.t(zh, en);
    let inner = ui.panel(area, metric.0, CYAN, false);
    ui.bind(area, KeyCode::Enter);
    let comparing = app.baseline.is_some();
    let offset = if inner.height >= 12 { 1 } else { 0 };
    let height = inner.height;
    let first = row(inner, offset);
    let last = row(inner, height - 1);
    if missing {
        ui.line(
            first,
            t("未记录错误分类", "breakdown is unavailable").fg(GOLD),
        );
    } else if comparing {
        let (relative, tint) = match (metric.1, previous) {
            (Some(now), Some(base)) if base > 0 => {
                let delta = i128::from(now) - i128::from(base);
                let diff = 100.0 * delta as f64 / base as f64;
                let text = if delta == 0 {
                    "0.0%".to_owned()
                } else if diff.abs() < 0.05 {
                    if delta > 0 {
                        "↑ <0.1%".into()
                    } else {
                        "↓ <0.1%".into()
                    }
                } else if diff.abs() > 99999.0 {
                    format!("{diff:+.2e}%")
                } else {
                    format!("{diff:+.1}%")
                };
                (text, change_color(app.errors_tab, selected, delta))
            }
            _ => ("—".to_owned(), MUTED),
        };
        ui.line(first, t("相对变化", "vs baseline").fg(MUTED));
        ui.right(first, relative.fg(tint).bold());
    } else {
        ui.line(first, t("当前值", "Current").fg(MUTED));
        ui.right(
            first,
            metric
                .1
                .map_or_else(
                    || "—".to_owned(),
                    |n| number(n.into(), inner.width - 10, false),
                )
                .fg(CYAN)
                .bold(),
        );
    }
    let max = metric
        .1
        .unwrap_or_default()
        .max(previous.unwrap_or_default());
    if comparing {
        let a_y = offset + 2;
        let b_y = a_y + if height >= 12 { 3 } else { 2 };
        for (y, id, value, color) in [(a_y, "A", metric.1, CYAN), (b_y, "B", previous, VIOLET)] {
            let r = row(inner, y);
            let v = value.map_or_else(|| "—".into(), |n| number(n.into(), 8, false));
            ui.line(r, id.fg(color).bold());
            ui.right(r, v.fg(color).bold());
            let meter = slice(r, 3, inner.width - 12);
            ui.meter(meter, value.unwrap_or(0), max, color);
        }
    } else {
        let r = row(inner, offset + 2);
        ui.line(
            r,
            Line::from(vec![
                " C ".fg(BG).bg(VIOLET).bold(),
                t("  选择基准", "  Add a baseline").fg(TEXT),
            ]),
        );
        ui.bind(r, KeyCode::Char('c'));
    }
    let description = meaning(lang, app.errors_tab, selected);
    let break_y = if height >= 12 { height - 5 } else { height - 4 };
    ui.line(
        row(inner, break_y),
        "─".repeat(inner.width as usize).fg(EDGE),
    );
    let rect = Rect::new(
        inner.x,
        inner.y + break_y + 1,
        inner.width,
        last.y - (inner.y + break_y),
    );
    ui.frame.render_widget(
        Paragraph::new(description)
            .fg(MUTED)
            .wrap(ratatui::widgets::Wrap { trim: true }),
        rect,
    );
}

pub(super) fn inspect(ui: &mut Ui, canvas: Rect, app: &App) {
    use KeyCode::*;
    let Some(current) = &app.current else { return };
    let lang = app.lang;
    let t = |zh, en| lang.t(zh, en);
    let index = app.selected_metric();
    let (title, value) = metrics(&current.summary, lang, app.errors_tab)[index];
    let baseline = app.baseline.as_ref();
    let previous = baseline.and_then(|old| metrics(&old.summary, lang, app.errors_tab)[index].1);
    let maximum = value.unwrap_or(0).max(previous.unwrap_or(0));
    // Give both meters exactly the same scale even when the counts have different widths.
    let digits = number(maximum.into(), 27, false).width().max(3) as u16;
    let area = centered(canvas, 68, if baseline.is_some() { 16 } else { 12 });
    ui.frame.render_widget(Clear, area);
    let inner = ui.panel(area, title, CYAN, true);
    let close = tail(inset(row(area, 0), 2, 0), 11);
    ui.right(close, t(" Esc 返回 ", " Esc Back ").fg(MUTED).bg(SURFACE));
    ui.bind(close, Esc);
    let intro = Rect::new(inner.x, inner.y + 1, inner.width, 2);
    ui.frame.render_widget(
        Paragraph::new(meaning(lang, app.errors_tab, index))
            .fg(MUTED)
            .wrap(ratatui::widgets::Wrap { trim: true }),
        intro,
    );
    for (i, r) in std::iter::once(current).chain(baseline).enumerate() {
        let (id, v, tint) = if i == 0 {
            ("A", value, CYAN)
        } else {
            ("B", previous, VIOLET)
        };
        let source = match &r.source {
            Source::ExampleA => t("示例 A", "Sample A").to_string(),
            Source::ExampleB => t("示例 B", "Sample B").to_string(),
            Source::File(path) => path_label(path, inner.width - 4),
        };
        let y = 3 + 4 * i as u16;
        ui.line(
            row(inner, y),
            Line::from(vec![
                format!(" {id} ").bg(tint).fg(BG).bold(),
                format!(" {source}").fg(TEXT),
            ]),
        );
        let n = v.map_or_else(|| "—".into(), |n| number(n.into(), 27, false));
        let r = row(inner, y + 1);
        ui.meter(
            slice(r, 0, inner.width - digits - 3),
            v.unwrap_or(0),
            maximum,
            tint,
        );
        ui.right(r, n.fg(tint).bold());
    }
    if baseline.is_some() {
        let (delta, tint) = match (value, previous) {
            (Some(a), Some(b)) => {
                let diff = i128::from(a) - i128::from(b);
                (
                    number(diff, 28, true),
                    change_color(app.errors_tab, index, diff),
                )
            }
            _ => ("—".into(), MUTED),
        };
        let r = row(inner, 10);
        ui.line(r, t("变化  A − B", "Change  A − B").fg(MUTED));
        ui.right(r, delta.fg(tint).bold());
    }
    let r = row(inner, inner.height - 2);
    let prev = t(" ↑ 上一项 ", " ↑ Previous ");
    let next = t(" ↓ 下一项 ", " ↓ Next ");
    ui.line(r, prev.bg(LIFT).fg(BLUE));
    ui.bind(slice(r, 0, prev.width() as u16), Up);
    ui.right(r, next.bg(LIFT).fg(BLUE));
    ui.bind(tail(r, next.width() as u16), Down);
}

fn parts(s: &Summary, errors: bool) -> Option<([u64; 3], u64)> {
    if errors {
        let counts = s.error_counts.as_ref()?;
        let sum: u128 = [
            counts.timeout,
            counts.dns,
            counts.connect,
            counts.tls,
            counts.redirect,
            counts.file_descriptor,
            counts.request,
            counts.other,
        ]
        .into_iter()
        .map(u128::from)
        .sum();
        if sum != u128::from(s.errors) {
            return None;
        }
        let rest = s
            .errors
            .checked_sub(counts.timeout)?
            .checked_sub(counts.connect)?;
        (s.errors > 0).then_some(([counts.timeout, counts.connect, rest], s.errors))
    } else {
        let total = s.matched.checked_add(s.filtered)?.checked_add(s.errors)?;
        (total > 0 && total == s.requests).then_some(([s.matched, s.filtered, s.errors], total))
    }
}

// Round cumulative endpoints and reserve a visible cell for every nonzero segment.
fn segments(values: [u64; 3], total: u64, width: u16) -> [u16; 3] {
    let mut slots = [0; 3];
    let mut sum = 0_u128;
    let mut start = 0_u16;
    for (i, value) in values.iter().enumerate() {
        if *value == 0 {
            continue;
        }
        sum += u128::from(*value);
        let reserve = values[i + 1..].iter().filter(|&&v| v > 0).count() as u16;
        let end = ((sum * u128::from(width) + u128::from(total) / 2) / u128::from(total)) as u16;
        let end = end.clamp(start + 1, width - reserve);
        slots[i] = end - start;
        start = end;
    }
    slots
}

fn stacked(ui: &mut Ui, area: Rect, values: [u64; 3], total: u64, colors: [Color; 3]) {
    let widths = segments(values, total, area.width);
    let fills = if Colored::ansi_color_disabled_memoized() {
        PATTERNS
    } else {
        ["▄"; 3]
    };
    let bars: Vec<Span> = widths
        .into_iter()
        .zip(colors)
        .zip(fills)
        .map(|((w, color), fill)| fill.repeat(w as usize).fg(color))
        .collect();
    ui.line(area, Line::from(bars));
}

fn distribution(ui: &mut Ui, area: Rect, current: &Summary, base: Option<&Summary>, errors: bool) {
    let l = ui.lang;
    let t = |zh, en| l.t(zh, en);
    let (title, labels, colors) = if errors {
        (
            t("错误分布", "Error mix"),
            [
                t("超时", "Timeout"),
                t("连接", "Connect"),
                t("其余", "Rest"),
            ],
            [GOLD, RED, VIOLET],
        )
    } else {
        (
            t("请求分布", "Request mix"),
            [
                t("匹配", "Matched"),
                t("已过滤", "Filtered"),
                t("错误", "Errors"),
            ],
            [GREEN, BLUE, RED],
        )
    };
    let inner = ui.panel(area, title, TEXT, false);
    let cols = if area.width >= 84 { 13 } else { 11 };
    let metric = |r: Rect, i: u16| slice(r, r.width - cols * (3 - i), cols);
    let legend_inside = area.height == 5 || base.is_none();
    let swatches = if Colored::ansi_color_disabled_memoized() {
        PATTERNS
    } else {
        ["■"; 3]
    };
    for (i, (&label, &color)) in labels.iter().zip(colors.iter()).enumerate() {
        let head = metric(row(inner, 0), i as u16);
        let r = if legend_inside {
            head
        } else {
            Rect::new(head.x, area.y, head.width, 1)
        };
        ui.right(
            r,
            format!(" {} {label} ", swatches[i]).fg(color).bg(SURFACE),
        );
    }
    for (i, s) in std::iter::once(current).chain(base).enumerate() {
        let r = row(inner, i as u16 + u16::from(legend_inside));
        ui.line(
            r,
            if i == 0 {
                "A".fg(CYAN).bold()
            } else {
                "B".fg(VIOLET).bold()
            },
        );
        let bars = slice(r, 3, inner.width - cols * 3 - 4);
        if let Some((values, total)) = parts(s, errors) {
            stacked(ui, bars, values, total, colors);
            for (j, n) in values.into_iter().enumerate() {
                ui.right(metric(r, j as u16), format!("{} ", pct(n, total)).fg(TEXT));
            }
        } else {
            ui.line(bars, t("暂无分布", "No breakdown").fg(MUTED));
            for j in 0..3 {
                ui.right(metric(r, j), "— ".fg(MUTED));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_nonzero_group_keeps_a_cell_at_any_supported_width() {
        for values in [
            [1, 0, 0],
            [0, 1, 2],
            [172, 820, 8],
            [u64::MAX - 2, 1, 1],
            [1, u64::MAX - 2, 1],
            [1, 1, u64::MAX - 2],
        ] {
            for width in 3..=136 {
                let result = segments(values, values.iter().sum(), width);
                assert_eq!(result.iter().sum::<u16>(), width);
                for (n, cells) in values.into_iter().zip(result) {
                    assert_eq!(n == 0, cells == 0);
                }
            }
        }
    }

    #[test]
    fn an_inconsistent_summary_does_not_draw_a_misleading_chart() {
        let mut s = Report::demo(false).summary;
        assert_eq!(parts(&s, false), Some(([172, 820, 8], 1000)));
        s.requests = 0;
        assert!(parts(&s, false).is_none());
        s.matched = u64::MAX;
        assert!(parts(&s, false).is_none());
        s.errors = 1;
        assert!(parts(&s, true).is_none());
        s.error_counts = None;
        assert!(parts(&s, true).is_none());
        assert_eq!(pct(1, u64::MAX), "<0.1%");
        assert_eq!(pct(u64::MAX - 1, u64::MAX), ">99.9%");
    }
}
