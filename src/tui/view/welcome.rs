use super::*;

// A five-row wordmark made from ordinary block elements, without a patched font.
const MARK: [[&str; 5]; 5] = [
    ["██████▄", "███████", "██   ██", "███████", "███████"],
    ["██   ██", "██     ", "██   ██", "    ▄█▀", "    ▄█▀"],
    ["██████▀", "█████  ", "██   ██", "  ▄█▀  ", "  ▄█▀  "],
    ["██ ▀█▄ ", "██     ", "██   ██", "▄█▀    ", "▄█▀    "],
    ["██  ▀█▄", "██     ", "▀█████▀", "███████", "███████"],
];

pub(super) fn draw(ui: &mut Ui, area: Rect, selected: usize) {
    use KeyCode::Char;
    let lang = ui.lang;
    let t = |zh, en| lang.t(zh, en);
    let space = centered(area, 51, 19);
    let roomy = space.height >= 17;
    let colors = [
        CYAN,
        Color::Rgb(108, 198, 240),
        BLUE,
        Color::Rgb(160, 162, 255),
        VIOLET,
    ];
    for (i, glyphs) in MARK.iter().enumerate() {
        let mut parts = Vec::new();
        for (j, glyph) in glyphs.iter().enumerate() {
            if j > 0 {
                parts.push(Span::raw("  "));
            }
            parts.push(glyph.fg(colors[j]));
        }
        ui.center(row(space, i as u16), Line::from(parts));
    }
    ui.center(
        row(space, if roomy { 6 } else { 5 }),
        t("查看与对比运行摘要", "Explore and compare run summaries").fg(MUTED),
    );
    let items = [
        (
            'o',
            t("打开摘要", "Open a summary"),
            t("选择本地 JSON 文件", "Choose a local JSON file"),
        ),
        (
            'd',
            t("体验示例", "Try the demo"),
            t("对比两份内置摘要", "Compare two sample runs"),
        ),
        (
            '?',
            t("快捷键", "Keyboard shortcuts"),
            t("查看导航与操作说明", "View controls and navigation"),
        ),
        (
            'q',
            t("退出", "Quit"),
            t("返回终端", "Return to your terminal"),
        ),
    ];
    let start = if roomy { 8 } else { 6 };
    let step = if roomy { 2 } else { 1 };
    let menu = Rect::new(space.x, space.y + start, space.width, 3 * step + 3);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(EDGE)
        .bg(SURFACE);
    ui.frame.render_widget(block, menu);
    for (i, (key, name, _)) in items.iter().enumerate() {
        let r = row(inset(menu, 2, 1), i as u16 * step);
        let active = i == selected;
        let accent = if active { CYAN } else { MUTED };
        if active {
            ui.paint(r, HILITE);
        }
        let marker = if active { "▌ › " } else { "    " };
        ui.line(
            r,
            Line::from(vec![
                marker.fg(accent),
                if active {
                    name.bold().fg(TEXT)
                } else {
                    name.fg(MUTED)
                },
            ]),
        );
        ui.right(
            inset(r, 2, 0),
            format!(" {} ", key.to_ascii_uppercase())
                .bg(if active { CYAN } else { LIFT })
                .fg(if active { BG } else { TEXT })
                .bold(),
        );
        ui.bind(r, Char(*key));
    }
    if menu.bottom() < space.bottom() {
        ui.center(row(space, space.height - 1), items[selected].2.fg(MUTED));
    }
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
                    t("打开摘要或选择基准文件", "Open a summary or set a baseline"),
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
                ("Enter", t("查看所选指标的完整数值", "Inspect exact values")),
                (
                    "S  /  X",
                    t("交换两份摘要或移除基准", "Swap or remove the baseline"),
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
