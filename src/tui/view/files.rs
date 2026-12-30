use super::*;

pub(super) fn draw(ui: &mut Ui, area: Rect, picker: &Picker) {
    let lang = ui.lang;
    let t = |zh, en| lang.t(zh, en);
    let guide = picker.purpose.is_baseline() || matches!(picker.purpose, Purpose::Current);
    if guide {
        let origin = row(area, 0);
        if let Some(path) = picker.purpose.current_path() {
            let label = t("当前", "Current");
            ui.line(
                origin,
                Line::from(vec![
                    format!(" {label} ").bold().fg(BG).bg(CYAN),
                    format!("  {}", name(path, area.width - label.width() as u16 - 6)).fg(TEXT),
                ]),
            );
        } else if matches!(picker.purpose, Purpose::Current) {
            ui.line(
                origin,
                t(
                    "  请先选要查看的新文件，再选基准文件。",
                    "  Choose the newer file first, then the baseline.",
                )
                .fg(MUTED),
            );
        } else {
            ui.line(
                origin,
                t(
                    "  选择一份摘要与当前示例对比。",
                    "  Choose a file to compare with the sample.",
                )
                .fg(MUTED),
            );
        }
    }
    let path = row(area, u16::from(guide));
    let up = if picker.typing() {
        t("目录", "Folder")
    } else {
        t("← 上级", "← Up")
    };
    let path_start = up.width() as u16 + 3;
    ui.line(
        path,
        Line::from(vec![
            format!(" {up} ").fg(BLUE).bg(LIFT).bold(),
            format!(" {}", path_label(&picker.dir, path.width - path_start - 1)).fg(MUTED),
        ]),
    );
    if !picker.typing() {
        ui.bind(slice(path, 0, path_start - 1), KeyCode::Left);
        ui.bind(
            slice(path, path_start, path.width - path_start),
            KeyCode::Char('p'),
        );
    }
    if let Some(input) = &picker.input {
        let form = centered(area, 78, 7);
        let fields = ui.panel(
            form,
            t("输入文件或目录路径", "Enter a file or folder path"),
            CYAN,
            true,
        );
        let input_row = row(fields, 1);
        edit(ui, input_row, ">", input, picker.cursor);
        ui.line(
            row(fields, 3),
            t(
                "相对路径从上方目录开始。",
                "Relative paths start in the folder above.",
            )
            .fg(MUTED),
        );
        return;
    }
    let split = area.width >= 70;
    let extra = u16::from(picker.filter.is_some()) + u16::from(guide);
    let list_y = area.y + 1 + extra;
    let width = if split {
        area.width * 55 / 100
    } else {
        area.width
    };
    let list = Rect::new(
        area.x,
        list_y,
        width,
        area.height - 1 - extra - u16::from(!split),
    );
    let inner = ui.panel(list, t("文件", "Files"), BLUE, true);
    if let Some(query) = &picker.filter {
        edit(ui, row(path, 1), "/", query, picker.cursor);
    }
    let count = if picker.truncated {
        t("部分文件 · P 输入路径", "Partial list · P for path").to_owned()
    } else {
        format!(
            "{} / {}",
            (picker.selected + 1).min(picker.len()),
            picker.len()
        )
    };
    ui.right(
        tail(inset(row(list, 0), 2, 0), count.width() as u16 + 2),
        format!(" {count} ").fg(MUTED).bg(SURFACE),
    );
    if picker.len() == 0 {
        let hint = if picker.filter.is_some() {
            t("没有匹配的文件", "No matching files")
        } else {
            t("没有 JSON 文件或子目录", "No JSON files or folders")
        };
        ui.center(row(inner, inner.height / 2 - 1), hint.fg(MUTED));
        let button = if picker.filter.is_some() {
            t(" Enter 清空筛选 ", " Enter Clear filter ")
        } else {
            t(" Enter 输入路径 ", " Enter Type a path ")
        };
        let action = row(inner, inner.height / 2 + 1);
        ui.center(action, button.fg(BG).bg(CYAN).bold());
        ui.bind(action, KeyCode::Enter);
    }
    let cap = inner.height as usize;
    let first = picker
        .selected
        .saturating_sub(cap / 2)
        .min(picker.len().saturating_sub(cap));
    for i in first..picker.len().min(first + cap) {
        let Some(entry) = picker.entry(i) else {
            continue;
        };
        let selected = i == picker.selected;
        let r = row(inner, (i - first) as u16);
        if selected {
            ui.paint(r, HILITE);
        }
        let icon = if entry.is_dir { "▸ " } else { "  " };
        let marker = if selected { "▌" } else { " " };
        let current = picker.purpose.current_path() == Some(entry.path.as_path());
        let tag = if current {
            t(" 当前 ", " Current ")
        } else {
            ""
        };
        let title = name(&entry.path, r.width - 5 - tag.width() as u16);
        let tint = if entry.is_dir {
            VIOLET
        } else if selected {
            TEXT
        } else {
            MUTED
        };
        ui.line(
            r,
            Line::from(vec![marker.fg(CYAN), icon.fg(VIOLET), title.fg(tint)]),
        );
        if current {
            ui.right(r, tag.bg(LIFT).fg(CYAN));
        }
        ui.targets.0.push((r, Target::File(i)));
    }
    if split {
        let preview = Rect::new(
            list.right() + 1,
            list.y,
            area.width - width - 1,
            list.height,
        );
        let inside = ui.panel(preview, t("摘要预览", "Preview"), CYAN, false);
        if picker.entry(picker.selected).is_some() {
            ui.bind(preview, KeyCode::Enter);
        }
        preview_file(ui, inside, picker);
    } else {
        let strip = row(area, area.height - 1);
        if picker
            .entry(picker.selected)
            .is_some_and(|e| picker.purpose.current_path() == Some(&e.path))
        {
            ui.line(
                strip,
                t(
                    "这是当前摘要，请另选一份基准",
                    "Current file. Choose a different baseline.",
                )
                .fg(GOLD),
            );
            return;
        }
        match &picker.preview {
            Some(Ok(s)) => {
                let left = format!("{} {}", t("已完成", "Completed"), pct(s.completed, s.total));
                let right = format!(
                    "{} {}",
                    t("错误", "Errors"),
                    number(s.errors.into(), 12, false)
                );
                ui.line(
                    strip,
                    Line::from(vec![left.fg(CYAN), "   ·   ".fg(MUTED), right.fg(RED)]),
                );
            }
            Some(Err(e)) => ui.line(strip, e.message(lang).fg(GOLD)),
            None => {}
        }
    }
}

fn edit(ui: &mut Ui, rect: Rect, prefix: &str, input: &str, cursor: usize) {
    let (left, right) = input.split_at(cursor);
    let before = clean_tail(left, rect.width as usize - 6);
    let x = rect.x + 3 + before.width() as u16;
    let text = format!("{before}{}", clean_tail(right, usize::MAX));
    ui.paint(rect, LIFT);
    ui.line(
        rect,
        Line::from(vec![format!(" {prefix} ").fg(CYAN).bold(), text.fg(TEXT)]),
    );
    ui.frame.set_cursor_position((x, rect.y));
}

fn preview_file(ui: &mut Ui, area: Rect, p: &Picker) {
    let lang = ui.lang;
    let t = |zh, en| lang.t(zh, en);
    let Some(entry) = p.entry(p.selected) else {
        ui.center(
            row(area, area.height / 2),
            t("选中文件后在这里预览", "Select a file to preview").fg(MUTED),
        );
        return;
    };
    ui.line(row(area, 0), name(&entry.path, area.width).bold().fg(TEXT));
    if p.purpose.current_path() == Some(entry.path.as_path()) {
        ui.center(
            row(area, area.height / 2 - 1),
            t("这是当前摘要", "This is the current file")
                .fg(CYAN)
                .bold(),
        );
        ui.center(
            row(area, area.height / 2 + 1),
            t("请另选一份基准", "Choose a different baseline").fg(MUTED),
        );
        return;
    }
    let current = match &p.preview {
        Some(Ok(summary)) => summary,
        None => {
            let folder = if !p.truncated && p.entries.iter().all(|e| e.is_dir) {
                t("此处没有 JSON 文件", "No JSON files here")
            } else {
                t("子目录", "Folder")
            };
            ui.center(row(area, area.height / 2 - 1), folder.fg(VIOLET).bold());
            ui.center(
                row(area, area.height / 2 + 1),
                t("Enter 进入目录", "Enter to open folder").fg(TEXT),
            );
            if !p.typing() {
                let path = row(area, area.height - 1);
                ui.center(
                    path,
                    t(" P  输入或粘贴路径 ", " P  Type or paste a path ")
                        .fg(BLUE)
                        .bg(LIFT),
                );
                ui.bind(path, KeyCode::Char('p'));
            }
            return;
        }
        Some(Err(e)) => {
            let message = Rect::new(area.x, area.y + 2, area.width, area.height - 4);
            ui.frame.render_widget(
                Paragraph::new(e.message(lang))
                    .fg(GOLD)
                    .wrap(ratatui::widgets::Wrap { trim: true }),
                message,
            );
            ui.line(
                row(area, area.height - 1),
                t("请选择其他摘要文件", "Choose another summary").fg(MUTED),
            );
            return;
        }
    };
    let header = row(area, if area.height < 10 { 1 } else { 2 });
    ui.line(header, t("完成率", "Completion").fg(MUTED));
    ui.right(
        header,
        pct(current.completed, current.total).fg(CYAN).bold(),
    );
    ui.meter(row(header, 1), current.completed, current.total, CYAN);
    let metrics = [
        (t("总计", "Total"), current.total, TEXT),
        (t("请求数", "Requests"), current.requests, TEXT),
        (t("匹配", "Matched"), current.matched, GREEN),
        (t("已过滤", "Filtered"), current.filtered, BLUE),
        (t("错误", "Errors"), current.errors, RED),
        (t("已跳过", "Skipped"), current.skipped, MUTED),
    ];
    let step = if area.height >= 17 { 2 } else { 1 };
    for (i, (label, value, color)) in metrics.iter().enumerate() {
        let r = row(area, 5.min(area.height - 6) + i as u16 * step);
        ui.line(r, label.fg(MUTED));
        ui.right(
            r,
            number((*value).into(), area.width - 11, false).fg(*color),
        );
    }
}
