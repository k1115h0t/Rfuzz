use super::*;
use action::Cmd;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{backend::TestBackend, Terminal};

fn app() -> App {
    App::new(Lang::Zh, Mode::Dark, false, PathBuf::from("."))
}
fn key(a: &mut App, c: KeyCode) {
    a.key(KeyEvent::new(c, KeyModifiers::NONE))
}
fn screen(a: &App, w: u16, h: u16) -> (String, ui::Targets) {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    let mut targets = ui::Targets::default();
    term.draw(|frame| ui::render(frame, a, &mut targets))
        .unwrap();
    let mut lines = Vec::new();
    for row in term.backend().buffer().content.chunks(w as usize) {
        let mut s = String::new();
        let mut skip = 0;
        for cell in row {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            s.push_str(cell.symbol());
            skip = unicode_width::UnicodeWidthStr::width(cell.symbol()).saturating_sub(1);
        }
        lines.push(s.trim_end().to_owned());
    }
    (lines.join("\n"), targets)
}
#[test]
fn drafts_do_not_replace_open_summaries() {
    let mut a = app();
    a.manager.demo();
    assert_eq!(a.manager.tasks.len(), 3);
    a.command(Cmd::Enter);
    a.command(Cmd::Errors);
    a.move_by(3);
    a.command(Cmd::Blank);
    assert_eq!(a.manager.tasks.len(), 4);
    a.jump(1);
    assert_eq!(a.manager.task().unwrap().cursor(), 3);
}
#[test]
fn all_main_screens_render_at_breakpoints() {
    let mut a = app();
    a.manager.demo();
    for w in [60, 80, 90, 119, 120, 130, 150, 200] {
        for h in [16, 24, 34] {
            a.jump(0);
            assert!(screen(&a, w, h).0.contains("rfuzz"));
            for cmd in [Cmd::Setup, Cmd::Results, Cmd::Errors, Cmd::Logs] {
                a.command(cmd);
                let content = screen(&a, w, h).0;
                assert!(content.contains("rfuzz"), "{w}x{h}");
            }
        }
    }
}
#[test]
fn filtered_palette_activates_visible_command() {
    let mut a = app();
    a.command(Cmd::Palette);
    a.paste("rename");
    key(&mut a, KeyCode::Enter);
    assert!(matches!(a.dialog, Some(state::dialog::Dialog::Rename(_))));
}

#[test]
fn frame_snapshots_keep_semantic_rows_and_terminal_background() {
    use ratatui::style::{Color, Modifier};
    use ui::theme::{Depth, Theme};
    for (width, height) in [(60, 16), (80, 24), (130, 34), (200, 50)] {
        for (mode, depth) in [
            (Mode::Dark, Depth::Rgb),
            (Mode::Light, Depth::Rgb),
            (Mode::Auto, Depth::Mono),
            (Mode::Auto, Depth::Ansi),
        ] {
            let mut a = app();
            a.lang = Lang::En;
            a.theme = Theme::new(mode, depth, "");
            a.manager.demo();
            let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
            term.draw(|f| ui::render(f, &a, &mut ui::Targets::default()))
                .unwrap();
            let buf = term.backend().buffer();
            let normalized = buf
                .content
                .chunks(width as usize)
                .map(|row| {
                    row.iter()
                        .map(|c| c.symbol())
                        .collect::<String>()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect::<Vec<_>>();
            assert!(normalized[0].starts_with("rfuzz Offline Tasks 3"));
            assert!(normalized.last().unwrap().ends_with(": Commands ? Help"));
            assert!(
                normalized
                    .iter()
                    .any(|row| row.contains("Name Status Progress")),
                "{normalized:?}"
            );
            assert!(normalized.iter().any(|row| row.contains("Demo A")));
            assert_eq!(buf.content[0].bg, Color::Reset);
            if depth == Depth::Mono {
                assert!(buf
                    .content
                    .iter()
                    .all(|c| c.fg == Color::Reset && c.bg == Color::Reset));
            }
            if depth != Depth::Rgb {
                assert!(buf
                    .content
                    .iter()
                    .any(|c| c.modifier.contains(Modifier::REVERSED)));
            }
        }
    }
}
#[test]
fn loss_confirmation_defaults_to_cancel_and_undo_has_a_deadline() {
    let mut a = app();
    a.manager.demo();
    a.jump(2);
    let id = a.manager.active;
    a.command(Cmd::Remove);
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.manager.tasks.len(), 3);
    a.command(Cmd::Remove);
    key(&mut a, KeyCode::Char('y'));
    assert_eq!(a.manager.tasks.len(), 2);
    a.command(Cmd::Undo);
    assert_eq!(a.manager.active, id);
    assert_eq!(a.manager.current(), 1);
    a.command(Cmd::Remove);
    key(&mut a, KeyCode::Char('y'));
    a.tick(a.now + Duration::from_secs(5));
    a.command(Cmd::Undo);
    assert_eq!(a.manager.tasks.len(), 2);
}
#[test]
fn rename_keeps_cjk_text_and_typing_never_fires_a_shortcut() {
    let mut a = app();
    a.command(Cmd::Rename);
    a.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    a.paste("今日q");
    key(&mut a, KeyCode::Left);
    key(&mut a, KeyCode::Char('新'));
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.manager.task().unwrap().name, "今日新q");
    assert!(!a.quit);
    a.command(Cmd::Quit);
    assert!(a.dialog.is_some());
    key(&mut a, KeyCode::Esc);
    assert!(!a.quit);
}
#[test]
fn shortcuts_are_scoped_to_inputs_and_modal_mouse_targets() {
    let mut a = app();
    a.manager.demo();
    let (_, targets) = screen(&a, 130, 34);
    assert!(matches!(targets.hit(4, 3), Some(action::Action::Jump(1))));
    a.command(Cmd::Palette);
    let (_, targets) = screen(&a, 130, 34);
    assert_eq!(targets.hit(4, 3), None);
    a.paste("no-such-command");
    key(&mut a, KeyCode::Enter);
    assert!(a.typing());
    key(&mut a, KeyCode::Esc);
    a.key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::ALT));
    assert_eq!(a.manager.current(), 1);
}
#[test]
fn repeated_navigation_keeps_sidebar_and_task_identity_after_reorder() {
    let mut a = app();
    a.manager.demo();
    a.jump(2);
    let id = a.manager.active;
    a.command(Cmd::Up);
    assert_eq!(a.manager.current(), 0);
    assert_eq!(a.manager.active, id);
    a.command(Cmd::Down);
    assert_eq!(a.manager.current(), 1);
    let mut key = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE);
    key.kind = KeyEventKind::Repeat;
    a.key(key);
    key.kind = KeyEventKind::Release;
    a.key(key);
    assert!(!a.quit)
}
#[test]
fn ascii_fallback_is_ascii_in_english() {
    let mut a = app();
    a.manager.demo();
    a.lang = Lang::En;
    a.ascii = true;
    for cmd in [
        Cmd::Overview,
        Cmd::Setup,
        Cmd::Results,
        Cmd::Errors,
        Cmd::Logs,
        Cmd::Help,
    ] {
        a.command(cmd);
        for width in [60, 80, 110, 130] {
            let text = screen(&a, width, 24).0;
            assert!(text.is_ascii(), "{text}");
        }
    }
}

#[test]
fn changing_tabs_and_creating_drafts_does_not_interrupt_playback() {
    let mut a = app();
    a.manager.demo();
    a.jump(1);
    a.command(Cmd::Pause);
    a.command(Cmd::Blank);
    let counts = |a: &App| {
        a.manager
            .tasks
            .iter()
            .filter_map(|t| t.data.as_ref().map(|s| s.completed))
            .collect::<Vec<_>>()
    };
    let first = counts(&a);
    assert!(a.advance_demos(Duration::from_secs(2)));
    assert_eq!(a.manager.current(), 3);
    let second = counts(&a);
    assert_eq!(first[0], second[0]);
    assert!(first[1] < second[1]);
    a.jump(1);
    a.command(Cmd::Pause);
    a.command(Cmd::Faster);
    a.advance_demos(Duration::from_secs(5));
    assert!(counts(&a)[0] > second[0]);
    a.command(Cmd::Stop);
    key(&mut a, KeyCode::Char('y'));
    let before = counts(&a);
    a.advance_demos(Duration::from_secs(10));
    assert_eq!(before[0], counts(&a)[0]);
    a.command(Cmd::Restart);
    assert_eq!(a.manager.tasks.len(), 5);
    assert_eq!(
        a.manager.task().unwrap().data.as_ref().unwrap().completed,
        0
    )
}
#[test]
fn an_import_cannot_be_converted_to_a_demo_by_control_keys() {
    let mut a = app();
    a.manager.load(
        state::task::Source::File("read-only.json".into()),
        report::Summary::sample(0),
    );
    for c in [
        Cmd::Pause,
        Cmd::Stop,
        Cmd::Slower,
        Cmd::Faster,
        Cmd::Restart,
    ] {
        assert!(c.disabled(&a).is_some());
        a.command(c);
        assert!(a.manager.task().unwrap().playback.is_none());
    }
    assert!(!a.advance_demos(Duration::from_secs(1)));
    assert_eq!(a.manager.tasks.len(), 1);
}

#[test]
fn a_full_demo_queue_follows_sidebar_order_and_never_steals_focus() {
    use state::playback::Phase;
    let mut a = app();
    a.manager.limit = 2;
    a.manager.demo();
    assert_eq!(a.manager.tasks[2].phase(), Some(Phase::Waiting));
    a.jump(1);
    a.command(Cmd::Logs);
    assert!(a.advance_demos(Duration::from_secs(20)));
    assert_eq!(a.manager.tasks[1].phase(), Some(Phase::Finished));
    assert_eq!(a.manager.tasks[2].phase(), Some(Phase::Playing));
    assert_eq!(a.manager.current(), 0);
    assert!(a.manager.tasks[2].unread > 0);
    a.jump(3);
    assert_eq!(a.manager.tasks[2].unread, 0);
    a.command(Cmd::PauseAll);
    assert!(!a.advance_demos(Duration::from_secs(2)));
    a.command(Cmd::PauseAll);
    assert!(a.advance_demos(Duration::from_secs(2)));
}
#[test]
fn removing_a_selection_and_undo_restore_both_rows_in_original_order() {
    let mut a = app();
    a.manager.demo();
    let ids = a.manager.tasks.iter().map(|t| t.id).collect::<Vec<_>>();
    a.command(Cmd::Mark);
    a.move_by(2);
    a.command(Cmd::Mark);
    a.command(Cmd::Remove);
    key(&mut a, KeyCode::Char('y'));
    assert_eq!(a.manager.tasks.len(), 1);
    assert_eq!(a.manager.tasks[0].id, ids[1]);
    a.command(Cmd::Undo);
    assert_eq!(
        a.manager.tasks.iter().map(|t| t.id).collect::<Vec<_>>(),
        ids
    )
}
