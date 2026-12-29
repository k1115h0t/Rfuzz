use std::fs;
use std::path::PathBuf;

use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode::*, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::Terminal;

use super::app::{App, Notice};
use super::report::{Report, Source};
use super::{view, Lang};

fn screen(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| view::render(frame, app)).unwrap();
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
    text
}

fn key(code: ratatui::crossterm::event::KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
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
