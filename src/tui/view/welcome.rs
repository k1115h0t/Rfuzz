use super::*;

pub(super) fn draw(ui: &mut Ui, area: Rect, app: &App) {
    let lang = ui.lang;
    let t = |zh, en| lang.t(zh, en);
    let tasks = app.home_actions();
    let zone = centered(area, 100, 21);
    let split = zone.width >= 72;
    let heading = if app.last.is_some() {
        t("继续查看或打开新摘要", "Pick up where you left off")
    } else {
        t("想查看什么？", "What would you like to see?")
    };
    let first = if zone.height >= 18 { 3 } else { 2 };
    let gap = if split { 3 } else { 0 };
    let width = if split {
        (zone.width - gap) / 2
    } else {
        zone.width
    };
    let rows = tasks.len() as u16;
    let step = ((zone.height - first) / rows).clamp(2, 4);
    let height = rows * step;
    let content = centered(zone, zone.width, height + first);
    ui.line(inset(row(content, 0), 1, 0), heading.fg(TEXT).bold());
    let list = Rect::new(content.x, content.y + first, width, height);
    for (i, action) in tasks.iter().enumerate() {
        let active = i == app.home_index;
        let y = list.y + step * i as u16;
        let item = Rect::new(list.x, y, width, step.min(3));
        if active {
            ui.paint(item, HILITE);
            for n in 0..item.height {
                ui.line(row(item, n), "▌".fg(CYAN));
            }
        }
        let indent = 4;
        let text = slice(item, indent, item.width - indent - 1);
        let title = row(text, u16::from(!split && step == 4));
        if active {
            ui.line(
                slice(row(item, title.y - item.y), 1, 2),
                " ›".fg(CYAN).bold(),
            );
        }
        ui.line(
            title,
            action.label.fg(if active { TEXT } else { BLUE }).bold(),
        );
        ui.right(
            inset(title, 1, 0),
            format!(" {} ", action.key.to_ascii_uppercase())
                .bg(if active { CYAN } else { LIFT })
                .fg(if active { BG } else { MUTED })
                .bold(),
        );
        let description = if action.key == 'v' {
            app.last
                .as_ref()
                .map(|last| report_name(&last.current, lang, text.width))
                .unwrap_or_default()
        } else {
            action.description.to_owned()
        };
        ui.line(
            row(text, title.y - text.y + 1),
            description.fg(if active { TEXT } else { MUTED }),
        );
        ui.bind(item, KeyCode::Char(action.key));
    }
    if split {
        let guide = Rect::new(list.right() + gap, list.y, zone.width - width - gap, height);
        guide_panel(ui, guide, app, tasks[app.home_index].key);
    }
}

fn guide_panel(ui: &mut Ui, area: Rect, app: &App, action: char) {
    let lang = ui.lang;
    let t = |zh, en| lang.t(zh, en);
    let title = match action {
        'v' => t("上次查看", "Last view"),
        'c' => t("两步完成对比", "Compare in two steps"),
        'q' => t("退出查看器", "Close the viewer"),
        _ => t("示例预览", "Sample preview"),
    };
    let inner = ui.panel(area, title, BLUE, false);
    let short = inner.height < 11;
    let y = if short { 0 } else { 1 };
    let last = inner.height - 1;
    let next = match action {
        'v' => t("继续查看", "Resume"),
        'c' => t("选择当前摘要", "Choose current file"),
        'd' => t("打开示例", "Open demo"),
        'q' => t("退出", "Quit"),
        _ => t("选择文件", "Choose a file"),
    };
    ui.center(
        row(inner, last),
        format!("  Enter   {next}  ").bg(CYAN).fg(BG).bold(),
    );
    ui.bind(row(inner, last), KeyCode::Enter);
    if action == 'c' {
        let step = if short { 3 } else { 5 };
        for (i, (label, text, color)) in [
            (
                t("当前摘要", "Current summary"),
                t("要查看的新文件", "The newer file"),
                CYAN,
            ),
            (
                t("基准摘要", "Baseline summary"),
                t("作为参照的旧文件", "An earlier reference file"),
                VIOLET,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let at = y + i as u16 * step;
            ui.line(
                row(inner, at),
                Line::from(vec![
                    format!(" {} ", i + 1).fg(BG).bg(color).bold(),
                    format!("  {label}").fg(TEXT).bold(),
                ]),
            );
            ui.line(
                slice(row(inner, at + 1), 5, inner.width - 5),
                text.fg(MUTED),
            );
        }
        if inner.height >= 12 {
            ui.center(
                row(inner, last - 2),
                t("顺序选反了也可以交换", "You can swap the files later").fg(MUTED),
            );
        }
        return;
    }
    if action == 'q' {
        let message = t(
            "退出后不会保留文件名和查看记录。原文件不会改变。",
            "Closing the viewer clears this session. Your files stay unchanged.",
        );
        ui.frame.render_widget(
            Paragraph::new(message)
                .wrap(ratatui::widgets::Wrap { trim: true })
                .fg(MUTED),
            Rect::new(inner.x, inner.y + y, inner.width, inner.height - y - 2),
        );
        return;
    }
    let sample = Report::demo(false);
    let last_view = app.last.as_ref().filter(|_| action == 'v');
    let report = last_view.map_or(&sample, |view| &view.current);
    let s = &report.summary;
    ui.line(
        row(inner, y),
        report_name(report, lang, inner.width).fg(TEXT).bold(),
    );
    let progress = row(inner, y + if short { 1 } else { 2 });
    ui.line(progress, t("完成率", "Completion").fg(MUTED));
    ui.right(progress, pct(s.completed, s.total).fg(CYAN).bold());
    ui.meter(row(progress, 1), s.completed, s.total, CYAN);
    let step = if inner.height >= 15 { 2 } else { 1 };
    for (i, (label, value, color)) in [
        (t("请求数", "Requests"), s.requests, TEXT),
        (t("匹配", "Matched"), s.matched, GREEN),
        (t("错误", "Errors"), s.errors, RED),
    ]
    .into_iter()
    .enumerate()
    {
        let r = row(progress, 2 + u16::from(!short) + i as u16 * step);
        ui.line(r, label.fg(MUTED));
        ui.right(r, number(value.into(), inner.width - 11, false).fg(color));
    }
    if inner.height >= 13 {
        let line = row(inner, last - 2);
        if let Some(b) = last_view.and_then(|view| view.baseline.as_ref()) {
            let label = t("基准", "Baseline");
            ui.line(line, label.fg(MUTED));
            ui.right(
                line,
                report_name(b, lang, inner.width - label.width() as u16 - 2).fg(VIOLET),
            );
        } else if action == 'o' {
            ui.center(
                line,
                t("也可以直接粘贴文件路径", "You can paste a path here").fg(MUTED),
            );
        } else if action == 'd' {
            ui.center(line, t("无需准备文件", "No files needed").fg(MUTED));
        }
    }
}

pub(super) fn actions(ui: &mut Ui, area: Rect, app: &App, index: usize) {
    let lang = ui.lang;
    let t = |zh, en| lang.t(zh, en);
    let items = app.report_actions();
    let count = items.len() as u16;
    let step = if area.height >= count * 2 + 7 { 2 } else { 1 };
    let box_area = centered(area, 60, count * step + 7);
    ui.frame.render_widget(Clear, box_area);
    let inside = ui.panel(box_area, t("更多操作", "Actions"), BLUE, true);
    let close = tail(inset(row(box_area, 0), 2, 0), 12);
    ui.right(close, t(" Esc 返回 ", " Esc Back ").fg(MUTED).bg(SURFACE));
    ui.bind(close, KeyCode::Esc);
    for (i, action) in items.iter().enumerate() {
        let line = row(inside, 1 + i as u16 * step);
        if i == index {
            ui.paint(line, HILITE);
            ui.line(line, "▌ › ".fg(CYAN).bold());
        }
        ui.line(slice(line, 4, line.width - 7), action.label.fg(TEXT).bold());
        ui.right(
            inset(line, 1, 0),
            format!(" {} ", action.key.to_ascii_uppercase())
                .fg(BLUE)
                .bg(LIFT),
        );
        ui.bind(line, KeyCode::Char(action.key));
    }
    ui.line(
        row(inside, inside.height - 4),
        "─".repeat(inside.width as usize).fg(EDGE),
    );
    ui.line(
        row(inside, inside.height - 3),
        items[index].description.fg(MUTED),
    );
    let bottom = row(inside, inside.height - 1);
    ui.line(bottom, t(" ↑↓ 选择 ", " ↑↓ Move ").fg(BLUE).bg(LIFT));
    ui.bind(slice(bottom, 0, 2), KeyCode::Up);
    ui.bind(slice(bottom, 2, 7), KeyCode::Down);
    ui.right(
        bottom,
        t(" Enter 确认 ", " Enter Select ").fg(BG).bg(CYAN).bold(),
    );
    ui.bind(tail(bottom, 14), KeyCode::Enter);
}

pub(super) fn help(ui: &mut Ui, area: Rect) {
    use KeyCode::*;
    let lang = ui.lang;
    let t = |zh, en| lang.t(zh, en);
    let r = centered(area, 66, 22);
    ui.frame.render_widget(Clear, r);
    let content = ui.panel(r, t("快捷键", "Keyboard shortcuts"), BLUE, true);
    let close = tail(row(content, 0), 9);
    ui.right(close, t("Esc 返回", "Esc Back").fg(MUTED));
    ui.bind(close, Esc);
    let compact = r.height < 22;
    let sections = [
        (
            t("导航", "Navigate"),
            vec![
                (
                    "↑ ↓  /  j k",
                    t("选择菜单、指标或文件", "Select a menu item, metric or file"),
                ),
                (
                    "Tab  /  1 2",
                    t("切换概览和错误分类", "Switch overview and errors"),
                ),
                (
                    "L  /  F2",
                    t("切换语言，输入时用 F2", "Language. Use F2 while typing"),
                ),
                if Colored::ansi_color_disabled_memoized() {
                    (
                        "NO_COLOR",
                        t("已启用单色显示", "Monochrome display enabled"),
                    )
                } else {
                    ("T", t("切换深色与浅色主题", "Toggle light and dark themes"))
                },
                (
                    "Esc  /  Q",
                    t(
                        "返回或退出，Ctrl+C 随时退出",
                        "Back or quit. Ctrl+C exits anytime",
                    ),
                ),
            ],
        ),
        (
            t("文件", "Files"),
            vec![
                (
                    "O  /  C",
                    t("打开一份摘要或对比两份", "Open or compare summaries"),
                ),
                (
                    "/  ·  P",
                    t("筛选文件名或输入路径", "Filter names or type a path"),
                ),
                (
                    "←  /  Enter",
                    t("上级目录或打开选中项", "Parent folder or open selection"),
                ),
                ("Ctrl+U", t("清空输入", "Clear the input")),
            ],
        ),
        (
            t("对比", "Comparison"),
            vec![
                (
                    "Enter / Space",
                    t("查看完整数值或更多操作", "Inspect a metric or open actions"),
                ),
                (
                    "S / X / U",
                    t(
                        "交换、移除基准或撤销移除",
                        "Swap, remove or restore baseline",
                    ),
                ),
                (
                    "R",
                    t(
                        "刷新，读取失败时保留旧值",
                        "Reload and keep data on failure",
                    ),
                ),
            ],
        ),
    ];
    let mut y = 0;
    for (title, entries) in sections {
        ui.line(row(content, y), title.fg(CYAN).bold());
        y += 1;
        for (keys, label) in entries {
            ui.line(
                row(content, y),
                Line::from(vec![format!("  {keys:<14}").fg(BLUE), label.fg(TEXT)]),
            );
            y += 1;
        }
        if !compact {
            y += 1;
        }
    }
    if content.height > 15 {
        ui.center(
            row(content, content.height - 1),
            t(
                "点击选中项可打开文件 · 滚轮上下移动",
                "Click the selected file to open · Scroll to move",
            )
            .fg(MUTED),
        );
    }
}
