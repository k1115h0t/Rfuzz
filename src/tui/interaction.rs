use std::fs;
use std::path::PathBuf;

use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{
    KeyCode::*, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::Terminal;

use super::app::{App, Notice};
use super::report::{Report, Source};
use super::{view, Lang};

fn screen(app: &App, width: u16, height: u16) -> String {
    rendered(app, width, height).0
}

fn rendered(app: &App, width: u16, height: u16) -> (String, view::Targets) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    let mut targets = view::Targets::default();
    terminal
        .draw(|frame| view::render(frame, app, &mut targets))
        .unwrap();
    let buf = terminal.backend().buffer();
    let mut text = String::new();
    for y in 0..height {
        let mut x = 0;
        while x < width {
            let symbol = buf[(x, y)].symbol();
            text.push_str(symbol);
            x += unicode_width::UnicodeWidthStr::width(symbol).max(1) as u16;
        }
        text.push('\n');
    }
    (text, targets)
}

fn key(code: ratatui::crossterm::event::KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn click(app: &mut App, label: &str) {
    use unicode_width::UnicodeWidthStr;
    let (screen, targets) = rendered(app, 94, 27);
    let (row, prefix) = screen
        .lines()
        .enumerate()
        .find_map(|(row, line)| Some((row, line.split_once(label)?.0)))
        .unwrap_or_else(|| panic!("Missing {label} in {screen}"));
    let event = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: prefix.width() as u16,
        row: row as u16,
        modifiers: KeyModifiers::NONE,
    };
    assert!(!targets.mouse(app, event));
}

#[test]
fn clicks_follow_visible_labels_and_overlays_block_underlying_actions() {
    let mut app = App::new(Lang::Zh, ".".into());
    click(&mut app, "体验示例");
    click(&mut app, "错误分类");
    assert!(app.errors_tab);
    click(&mut app, "连接");
    assert_eq!(app.selected_metric(), 2);
    click(&mut app, "相对变化");
    assert!(app.detail);
    click(&mut app, "更多操作");
    assert!(app.detail && app.menu.is_none());
    click(&mut app, "下一项");
    assert_eq!(app.selected_metric(), 3);
    click(&mut app, "Esc 返回");
    assert!(!app.detail);
    click(&mut app, "English");
    assert_eq!(app.lang, Lang::En);
    click(&mut app, "Actions");
    click(&mut app, "Remove baseline");
    assert!(app.baseline.is_none());
    click(&mut app, "Add a baseline");
    assert!(app.picker.unwrap().purpose.is_baseline());
}

#[test]
fn menus_help_and_comparison_work_in_both_languages() {
    let mut app = App::new(Lang::En, ".".into());
    assert!(screen(&app, 80, 24).contains("Open a summary"));
    app.key(key(Up));
    assert_eq!(app.home_index, 3);
    app.key(key(Char('d')));
    let overview = screen(&app, 80, 24);
    assert!(overview.contains("+40") && overview.contains("-12"));
    app.key(key(Char('s')));
    assert!(screen(&app, 80, 24).contains("-40"));
    app.key(key(Tab));
    app.key(key(Char('l')));
    assert_eq!(app.lang, Lang::Zh);
    let chinese = screen(&app, 80, 24).replace(' ', "");
    assert!(chinese.contains("错误分类") && chinese.contains("超时"));
    app.key(key(Char('?')));
    assert!(screen(&app, 54, 17).replace(' ', "").contains("快捷键"));
    app.key(key(Esc));
    assert!(app.errors_tab && !app.help);
    app.key(key(Char('x')));
    assert!(app.baseline.is_none());
    app.key(key(Esc));
    assert!(app.current.is_none());
    assert!(app.key(key(Char('q'))));
}

#[test]
fn ignores_key_releases_and_repeated_toggles() {
    let mut app = App::new(Lang::Zh, ".".into());
    let mut toggle = key(Char('l'));
    toggle.kind = KeyEventKind::Release;
    app.key(toggle);
    toggle.kind = KeyEventKind::Repeat;
    app.key(toggle);
    assert_eq!(app.lang, Lang::Zh);
    assert!(app.key(KeyEvent::new(Char('c'), KeyModifiers::CONTROL)));
}

#[test]
fn percentages_require_a_valid_denominator() {
    let mut app = App::new(Lang::En, ".".into());
    app.demo();
    assert!(screen(&app, 80, 24).contains("96.0%"));
    app.key(key(Char('x')));
    app.key(key(Char('2')));
    assert!(screen(&app, 80, 24).contains("0.8%"));
    let summary = &mut app.current.as_mut().unwrap().summary;
    summary.requests = 0;
    summary.error_counts = None;
    let out = screen(&app, 80, 24);
    assert!(out.contains("breakdown is unavailable"));
    assert!(!out.contains('%'));
    app.key(key(Char('r')));
    assert!(matches!(app.notice, Some(Notice::Sample)));
}

#[test]
fn tiny_windows_and_extreme_counts_render_without_overflow() {
    let mut app = App::new(Lang::En, ".".into());
    app.demo();
    app.current.as_mut().unwrap().summary.errors = u64::MAX;
    for (cols, rows) in [(1, 1), (38, 8), (53, 16), (54, 17), (80, 24), (130, 50)] {
        let out = screen(&app, cols, rows);
        if cols >= 54 {
            assert!(out.contains("Completed") && out.contains("Skipped"));
            assert!(out.contains("Quit"), "{cols}x{rows} footer was clipped");
            assert!(
                out.contains("L  中文"),
                "language switch missing at {cols}x{rows}"
            );
        } else if cols > 1 {
            assert!(out.contains("54×17"));
        }
    }
    app.key(key(Char('x')));
    assert!(screen(&app, 54, 17).contains("Relative"));
    app.key(key(Tab));
    assert!(screen(&app, 54, 17).contains("File descriptor"));
}

#[test]
fn input_handles_non_ascii_paths_and_refresh_is_atomic() {
    let dir = std::env::temp_dir().join(format!("rfuzz-tui-{}", rand::random::<u64>()));
    fs::create_dir(&dir).unwrap();
    let current = dir.join("当前 1.json");
    let baseline = dir.join("old.JSON");
    let sample = |n| {
        format!(
            r#"{{"total":{n},"completed":0,"requests":0,"matched":0,"filtered":0,"errors":0,"skipped":0}}"#
        )
    };
    fs::write(&current, sample(5)).unwrap();
    fs::write(&baseline, sample(2)).unwrap();
    let mut app = App::new(Lang::En, dir.clone());
    app.key(key(Enter));
    assert_eq!(app.picker.as_ref().unwrap().entries.len(), 2);
    app.key(key(Char('p')));
    app.paste("当前 1.json");
    assert!(screen(&app, 54, 17).contains("F2  中文"));
    app.key(key(F(2)));
    assert!(screen(&app, 54, 17).contains("F2  English"));
    assert!(screen(&app, 54, 17).replace(' ', "").contains("当前1.json"));
    app.key(key(Enter));
    assert_eq!(app.current.as_ref().unwrap().summary.total, 5);
    app.key(key(Char('c')));
    app.key(key(Enter));
    assert_eq!(app.baseline.as_ref().unwrap().summary.total, 2);
    fs::write(&current, sample(8)).unwrap();
    fs::write(&baseline, "not JSON").unwrap();
    app.key(key(Char('r')));
    assert!(matches!(app.notice, Some(Notice::BaselineFailed(_))));
    assert_eq!(app.current.as_ref().unwrap().summary.total, 5);
    assert_eq!(app.baseline.as_ref().unwrap().summary.total, 2);
    fs::write(&baseline, sample(3)).unwrap();
    app.key(key(Char('r')));
    assert!(matches!(app.notice, Some(Notice::Reloaded)));
    assert_eq!(app.current.as_ref().unwrap().summary.total, 8);
    assert_eq!(app.baseline.as_ref().unwrap().summary.total, 3);
    fs::remove_file(current).unwrap();
    fs::remove_file(baseline).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn refuses_directories_and_escapes_control_characters_in_names() {
    assert!(Report::open(PathBuf::from(".")).is_err());
    let mut app = App::new(Lang::En, ".".into());
    app.demo();
    app.current.as_mut().unwrap().source = Source::File("name\u{1b}[32m\u{202e}01.json".into());
    let out = screen(&app, 80, 24);
    assert!(!out.contains(['\u{1b}', '\u{202e}']));
    assert!(out.contains("01.json"));
}

#[test]
fn both_themes_keep_labels_and_controls_at_layout_breakpoints() {
    for lang in [Lang::En, Lang::Zh] {
        let mut app = App::new(lang, ".".into());
        app.demo();
        for (cols, rows) in [
            (54, 17),
            (55, 18),
            (66, 19),
            (70, 21),
            (72, 22),
            (75, 23),
            (76, 24),
            (80, 24),
            (94, 27),
            (100, 29),
            (136, 36),
            (210, 50),
        ] {
            for tab in ['1', '2'] {
                app.key(key(Char(tab)));
                let dark = screen(&app, cols, rows);
                for label in [
                    lang.t("概览", "Overview"),
                    lang.t("错误分类", "Errors"),
                    lang.t("退出", "Quit"),
                    lang.t("示例 A", "Sample A"),
                    lang.t("示例 B", "Sample B"),
                    if tab == '1' {
                        lang.t("已跳过", "Skipped")
                    } else {
                        lang.t("文件描述符", "File descriptor")
                    },
                ] {
                    assert!(dark.contains(label), "{cols}×{rows} lost {label}\n{dark}");
                }
                app.key(key(Char('t')));
                assert!(app.light);
                let light = screen(&app, cols, rows);
                assert_eq!(
                    light
                        .lines()
                        .skip_while(|line| !line.contains("Rfuzz"))
                        .skip(1)
                        .collect::<Vec<_>>(),
                    dark.lines()
                        .skip_while(|line| !line.contains("Rfuzz"))
                        .skip(1)
                        .collect::<Vec<_>>()
                );
                app.key(key(Char('t')));
            }
        }
    }
}

#[test]
fn inspect_keeps_exact_signed_counts_and_each_tab_remembers_its_selection() {
    let mut app = App::new(Lang::En, ".".into());
    app.demo();
    app.current.as_mut().unwrap().summary.errors = u64::MAX;
    app.baseline.as_mut().unwrap().summary.errors = 0;
    app.key(key(Enter));
    let exact = screen(&app, 54, 17);
    assert!(exact.contains("+18,446,744,073,709,551,615"));
    app.key(key(Char('j')));
    assert!(screen(&app, 54, 17).contains("Skipped"));
    app.key(key(Char('?')));
    assert!(app.help && app.detail);
    app.key(key(Esc));
    assert!(app.detail && !app.help);
    app.key(key(Esc));
    app.key(key(Tab));
    app.key(key(End));
    assert_eq!(app.selected_metric(), 7);
    app.key(key(Tab));
    assert_eq!(app.selected_metric(), 6);
    app.key(key(Char('k')));
    app.key(key(Char('s')));
    app.key(key(Enter));
    assert!(screen(&app, 54, 17).contains("-18,446,744,073,709,551,615"));
}

#[test]
fn filtering_previews_only_the_selection_and_reserves_shortcuts_for_text() {
    let dir = std::env::temp_dir().join(format!("rfuzz-filter-{}", rand::random::<u64>()));
    fs::create_dir(&dir).unwrap();
    let sample = dir.join("Qtl 中文.JSON");
    let broken = dir.join("broken.json");
    fs::write(&sample, r#"{"total":10,"completed":9,"requests":9,"matched":4,"filtered":4,"errors":1,"skipped":0}"#).unwrap();
    fs::write(&broken, "{").unwrap();
    let mut app = App::new(Lang::En, dir.clone());
    app.key(key(Char('o')));
    assert!(screen(&app, 80, 24).contains("Invalid JSON"));
    app.key(key(Char('/')));
    for ch in "qtl".chars() {
        assert!(!app.key(key(Char(ch))));
    }
    assert!(!app.light && app.lang == Lang::En);
    app.paste(" 中文");
    assert!(screen(&app, 80, 24).contains("90.0%"));
    app.paste("X");
    assert!(screen(&app, 54, 17).contains("No matching files"));
    assert!(app.picker.as_ref().unwrap().preview.is_none());
    app.key(key(Backspace));
    assert!(screen(&app, 54, 17).contains("90.0%"));
    app.key(KeyEvent::new(Char('u'), KeyModifiers::CONTROL));
    assert_eq!(app.picker.as_ref().unwrap().len(), 2);
    app.key(key(Esc));
    assert_eq!(app.picker.as_ref().unwrap().choice(), Some(sample.clone()));
    app.key(key(Enter));
    assert_eq!(app.current.unwrap().summary.total, 10);
    fs::remove_file(sample).unwrap();
    fs::remove_file(broken).unwrap();
    fs::remove_dir(dir).unwrap();
}

fn sample_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rfuzz-view-{}", rand::random::<u64>()));
    fs::create_dir(&dir).unwrap();
    let json = |errors| {
        format!(
            r#"{{"total":100,"completed":100,"requests":100,"matched":10,"filtered":{},"errors":{errors},"skipped":0}}"#,
            90 - errors
        )
    };
    fs::write(dir.join("01 当前.json"), json(8)).unwrap();
    fs::write(dir.join("02 基准.json"), json(20)).unwrap();
    fs::write(dir.join("03 损坏.json"), "{").unwrap();
    dir
}

fn remove_samples(dir: PathBuf) {
    for name in ["01 当前.json", "02 基准.json", "03 损坏.json"] {
        fs::remove_file(dir.join(name)).unwrap();
    }
    fs::remove_dir(dir).unwrap();
}

#[test]
fn compare_inspect_and_resume_with_just_arrows_enter_and_escape() {
    let dir = sample_dir();
    for lang in [Lang::Zh, Lang::En] {
        let mut app = App::new(lang, dir.clone());
        app.key(key(Down));
        app.key(key(Enter));
        let first = screen(&app, 80, 24);
        assert!(first.contains("1/2") && first.contains("01 当前.json"));
        app.key(key(Enter));
        assert!(app.current.is_none());
        let second = screen(&app, 80, 24);
        assert!(second.contains("2/2") && second.contains("01 当前.json"));
        assert_eq!(
            app.picker.as_ref().unwrap().choice(),
            Some(dir.join("02 基准.json"))
        );
        app.key(key(Enter));
        let comparison = screen(&app, 80, 24);
        assert!(comparison.contains("-60.0%") && comparison.contains("-12"));
        app.key(key(Right));
        app.key(key(Down));
        app.key(key(Enter));
        assert!(app.detail && app.errors_tab);
        app.key(key(Esc));
        app.key(key(Esc));
        let last = screen(&app, 80, 24);
        assert!(last.contains(lang.t("继续上次查看", "Resume last view")));
        assert!(last.contains(lang.t("错误", "Errors")) && last.contains("02 基准.json"));
        assert!(!app.key(key(Esc)), "Back must not quit twice");
        app.key(key(Enter));
        assert!(app.errors_tab && !app.detail);
        assert_eq!(app.selected_metric(), 1);
        assert_eq!(app.current.unwrap().summary.errors, 8);
        assert_eq!(app.baseline.unwrap().summary.errors, 20);
    }
    remove_samples(dir);
}

#[test]
fn bad_or_duplicate_second_file_and_back_keep_the_previous_session() {
    let dir = sample_dir();
    let mut app = App::new(Lang::Zh, dir.clone());
    app.demo();
    app.key(key(End));
    app.key(key(Esc));
    app.key(key(Char('c')));
    app.key(key(Char('/')));
    app.paste("当前");
    app.key(key(Enter));
    app.key(key(Home));
    app.key(key(Enter));
    assert!(matches!(app.notice, Some(Notice::Duplicate)));
    app.key(key(End));
    app.key(key(Enter));
    assert!(matches!(app.notice, Some(Notice::Failed(_))));
    assert!(app.current.is_none());
    assert!(app.last.is_some());
    app.key(key(Esc));
    let p = app.picker.as_ref().unwrap();
    assert_eq!(p.filter.as_deref(), Some("当前"));
    assert_eq!(p.choice(), Some(dir.join("01 当前.json")));
    app.key(key(Esc));
    app.key(key(Esc));
    app.key(key(Enter));
    assert!(matches!(
        app.current.as_ref().unwrap().source,
        Source::ExampleA
    ));
    assert!(matches!(
        app.baseline.as_ref().unwrap().source,
        Source::ExampleB
    ));
    assert_eq!(app.selected_metric(), 6);
    remove_samples(dir);
}

#[test]
fn a_paste_is_editable_before_it_opens_and_preserves_the_view_on_error() {
    let dir = sample_dir();
    let mut app = App::new(Lang::En, dir.clone());
    app.demo();
    app.paste("01 当前.json\n02 基准.json");
    assert!(matches!(app.notice, Some(Notice::BadPaste)));
    assert!(app.picker.is_none());
    app.paste("\"01 旧前.json\"\r\n");
    app.key(key(Enter));
    assert!(matches!(app.notice, Some(Notice::Failed(_))));
    assert!(app.baseline.is_some());
    app.key(key(Home));
    for _ in 0..5 {
        app.key(key(Right));
    }
    app.key(key(Backspace));
    app.paste("当");
    app.key(key(End));
    app.key(key(Left));
    app.key(key(Delete));
    app.key(key(Char('"')));
    assert_eq!(
        app.picker.as_ref().unwrap().choice(),
        Some(dir.join("01 当前.json"))
    );
    app.key(key(Enter));
    assert!(app.picker.is_none() && app.baseline.is_none());
    assert_eq!(app.current.unwrap().summary.total, 100);
    remove_samples(dir);
}

#[test]
fn actions_offer_an_undo_only_when_it_will_restore_a_baseline() {
    let mut app = App::new(Lang::Zh, ".".into());
    app.demo();
    click(&mut app, "更多操作");
    click(&mut app, "移除基准");
    assert!(app.baseline.is_none());
    click(&mut app, "撤销");
    assert!(app.baseline.is_some());
    app.key(key(Char('x')));
    app.key(key(Char(' ')));
    let menu = screen(&app, 54, 17);
    assert!(menu.contains("撤销移除") && !menu.contains("交换当前与基准"));
    app.key(key(Down));
    app.key(key(Enter));
    assert!(app.menu.is_none() && app.baseline.is_some());
    app.key(key(Char('s')));
    let out = screen(&app, 80, 24);
    assert!(out.contains("+150.0%") && out.contains("+12"));
    app.baseline.as_mut().unwrap().summary.errors = 0;
    let zero = screen(&app, 80, 24);
    assert!(zero.contains("基准为零") && !zero.contains("inf%"));
}

#[test]
fn empty_states_offer_an_action_and_direct_entry_returns_to_its_origin() {
    let dir = std::env::temp_dir().join(format!("rfuzz-empty-{}", rand::random::<u64>()));
    fs::create_dir(&dir).unwrap();
    let mut app = App::new(Lang::En, dir.clone());
    app.key(key(Enter));
    let empty = screen(&app, 54, 17);
    assert!(empty.contains("No JSON files") && empty.contains("Enter Type a path"));
    app.key(key(Enter));
    app.key(key(Enter));
    assert!(matches!(app.notice, Some(Notice::NeedPath)));
    app.key(key(Esc));
    app.key(key(Esc));
    app.paste("q.json");
    assert!(app.picker.as_ref().unwrap().entries.is_empty());
    app.key(key(Esc));
    assert!(app.picker.is_none());
    app.demo();
    app.key(key(Char('p')));
    app.paste("not a file.json");
    app.key(key(Esc));
    assert!(app.picker.is_none() && app.baseline.is_some());
    fs::remove_dir(dir).unwrap();
}

#[test]
fn headline_keeps_small_differences_visible_when_large_counts_round_together() {
    let mut app = App::new(Lang::En, ".".into());
    app.demo();
    app.current.as_mut().unwrap().summary.errors = u64::MAX;
    app.baseline.as_mut().unwrap().summary.errors = u64::MAX - 1;
    let out = screen(&app, 54, 17);
    assert!(out
        .lines()
        .any(|l| l.contains("Errors") && l.contains("+1") && l.contains("<0.1%")));
    app.key(key(Char('s')));
    assert!(screen(&app, 54, 17)
        .lines()
        .any(|l| l.contains("Errors") && l.contains("-1")));
}

#[test]
fn comparison_resets_an_empty_filter_and_labels_the_current_file_even_when_narrow() {
    let dir = sample_dir();
    let mut app = App::new(Lang::En, dir.clone());
    for code in [Char('c'), Enter, Char('/')] {
        app.key(key(code));
    }
    app.paste("missing");
    let page = screen(&app, 54, 17);
    assert!(page.contains("No matching files") && page.contains("Clear filter"));
    app.key(key(Enter));
    assert_eq!(app.picker.as_ref().unwrap().len(), 3);
    app.key(key(Esc));
    let files = screen(&app, 54, 17);
    assert!(files.contains("Current") && files.contains("Compare") && files.contains("Back"));
    app.key(key(Esc));
    assert!(screen(&app, 54, 17).contains("1/2"));
    remove_samples(dir);
}
