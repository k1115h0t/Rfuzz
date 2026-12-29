use super::*;

pub(super) fn draw(ui: &mut Ui, area: Rect, picker: &Picker) {
    let lang = ui.lang;
    let t = |zh, en| lang.t(zh, en);
    let path = row(area, 0);
    ui.line(
        path,
        Line::from(vec![
            "  /  ".fg(BLUE).bold(),
            path_label(&picker.dir, path.width - 7).fg(MUTED),
        ]),
    );
    if let Some(input) = &picker.input {
        let form = centered(area, 78, 7);
        let fields = ui.panel(
            form,
            t("输入文件或目录路径", "Enter a file or folder path"),
            CYAN,
            true,
        );
        let input_row = row(fields, 1);
        edit(ui, input_row, ">", input);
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
    let extra = if picker.filter.is_some() { 1 } else { 0 };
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
        edit(ui, row(area, 1), "/", query);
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
        ui.center(row(inner, inner.height / 2), hint.fg(MUTED));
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
        let title = name(&entry.path, r.width - 5);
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
        preview_file(ui, inside, picker);
        if picker.entry(picker.selected).is_some() {
            ui.bind(preview, KeyCode::Enter);
        }
    } else {
        let strip = row(area, area.height - 1);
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

fn edit(ui: &mut Ui, rect: Rect, prefix: &str, input: &str) {
    let text = clean_tail(input, rect.width as usize - 5);
    let x = rect.x + 3 + text.width() as u16;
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
        ui.center(row(area, area.height / 2), "—".fg(MUTED));
        return;
    };
    ui.line(row(area, 0), name(&entry.path, area.width).bold().fg(TEXT));
    let current = match &p.preview {
        Some(Ok(summary)) => summary,
        None => {
            ui.center(row(area, area.height / 2 - 1), "▸  /".fg(VIOLET).bold());
            ui.center(
                row(area, area.height / 2 + 1),
                t("Enter 进入目录", "Enter to open folder").fg(MUTED),
            );
            return;
        }
        Some(Err(e)) => {
            let message = Rect::new(area.x, area.y + 2, area.width, area.height - 2);
            ui.frame.render_widget(
                Paragraph::new(e.message(lang))
                    .fg(GOLD)
                    .wrap(ratatui::widgets::Wrap { trim: true }),
                message,
            );
            return;
        }
    };
    let header = row(area, 2);
    ui.line(header, t("完成率", "Completion").fg(MUTED));
    ui.right(
        header,
        pct(current.completed, current.total).fg(CYAN).bold(),
    );
    ui.meter(row(area, 3), current.completed, current.total, CYAN);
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
