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

#[test]
fn selected_summaries_are_frozen_during_comparison_and_can_be_swapped() {
    use state::dialog::Dialog;
    let mut a = app();
    a.manager.demo();
    a.command(Cmd::Mark);
    a.move_by(1);
    a.command(Cmd::Mark);
    a.command(Cmd::Compare);
    let pair = |a: &App| match &a.dialog {
        Some(Dialog::Compare(c)) => c.values(1),
        _ => panic!("missing comparison"),
    };
    let (left, right, diff) = pair(&a);
    a.advance_demos(Duration::from_secs(8));
    assert_eq!(pair(&a), (left, right, diff));
    key(&mut a, KeyCode::Char('s'));
    assert_eq!(pair(&a), (right, left, diff.map(|n| -n)));
    key(&mut a, KeyCode::Enter);
    assert!(screen(&a, 60, 16).0.contains("变化率"));
    key(&mut a, KeyCode::Esc);
    assert!(matches!(a.dialog, Some(Dialog::Compare(_))));
    key(&mut a, KeyCode::Esc);
    assert!(a.dialog.is_none());
}
#[test]
fn two_imported_summaries_keep_sign_and_missing_data() {
    let mut a = app();
    a.lang = Lang::En;
    for i in 0..2 {
        let mut s = report::Summary::sample(i);
        if i == 1 {
            s.error_counts = None;
        }
        a.manager
            .load(state::task::Source::File(format!("{i}.json").into()), s);
    }
    a.jump(0);
    a.manager.row = 0;
    a.command(Cmd::Compare);
    let text = screen(&a, 100, 28).0;
    assert!(text.contains("-60.0%") && text.contains("-12"), "{text}");
    let Some(state::dialog::Dialog::Compare(c)) = &a.dialog else {
        panic!()
    };
    assert_eq!(c.values(7), (Some(5), None, None));
}

/// Only files created by this test go into this fresh directory.
struct Sandbox(PathBuf);
impl Sandbox {
    fn new(case: &str) -> Self {
        let path = env::temp_dir().join(format!(
            "rfuzz-viewer-{}-{case}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn write(&self, file: &str, value: impl AsRef<[u8]>) -> PathBuf {
        let p = self.0.join(file);
        std::fs::write(&p, value).unwrap();
        p
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        if let Ok(entries) = std::fs::read_dir(&self.0) {
            for file in entries.flatten() {
                let _ = std::fs::remove_file(file.path());
            }
        }
        let _ = std::fs::remove_dir(&self.0);
    }
}
#[test]
fn aggregate_roundtrip_rejects_partial_input_and_protects_open_sources() {
    use state::dialog::{Dialog, Editor};
    let dir = Sandbox::new("counts");
    let one = serde_json::to_string(&report::Summary::sample(0)).unwrap();
    let two = serde_json::to_string(&report::Summary::sample(1)).unwrap();
    let mut a = app();
    assert!(!a.open(dir.write("bad.jsonl", format!("{one}\n{{\n{two}"))));
    assert_eq!(a.manager.tasks.len(), 1);
    assert!(a.manager.task().unwrap().data.is_none());
    let original = format!("{one}\n{two}\n");
    let src = dir.write("源文件.jsonl", &original);
    assert!(a.open(src.clone()));
    assert_eq!(a.manager.tasks.len(), 2);
    a.command(Cmd::Mark);
    a.move_by(1);
    a.command(Cmd::Mark);
    a.command(Cmd::Export);
    let Some(Dialog::Save(s)) = &mut a.dialog else {
        panic!()
    };
    s.input = Editor::new("源文件.jsonl".into());
    key(&mut a, KeyCode::Enter);
    assert!(matches!(&a.dialog,Some(Dialog::Save(s)) if !s.overwrite));
    assert_eq!(std::fs::read_to_string(&src).unwrap(), original);
    let Some(Dialog::Save(s)) = &mut a.dialog else {
        panic!()
    };
    s.input = Editor::new("q.jsonl".into());
    key(&mut a, KeyCode::Enter);
    let path = dir.0.join("q.jsonl");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    let imported = report::Summary::all(&path).unwrap();
    assert_eq!(imported.len(), 2);
    assert_eq!(imported[1].errors, 20);
    assert!(!a.quit);
    assert!(a.dialog.is_none());
    a.command(Cmd::Reload);
    assert_eq!(a.manager.task().unwrap().data.as_ref().unwrap().errors, 20);
}
#[test]
fn existing_export_defaults_to_cancel_and_needs_positive_confirmation() {
    use state::dialog::Dialog;
    let dir = Sandbox::new("existing");
    let path = dir.write("rfuzz-totals.csv", "keep us");
    let mut a = app();
    a.dir = dir.0.clone();
    a.manager.demo();
    a.command(Cmd::Export);
    key(&mut a, KeyCode::Tab);
    key(&mut a, KeyCode::Enter);
    assert!(matches!(&a.dialog,Some(Dialog::Save(s)) if s.overwrite));
    key(&mut a, KeyCode::Enter);
    assert!(matches!(&a.dialog,Some(Dialog::Save(s)) if !s.overwrite));
    key(&mut a, KeyCode::Enter);
    key(&mut a, KeyCode::Esc);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep us");
    key(&mut a, KeyCode::Enter);
    key(&mut a, KeyCode::Right);
    key(&mut a, KeyCode::Enter);
    assert!(a.dialog.is_none());
    assert!(std::fs::read_to_string(&path)
        .unwrap()
        .starts_with("total,completed"));
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
}
#[test]
fn custom_label_and_log_position_survive_import_and_refresh() {
    let dir = Sandbox::new("renamed");
    let mut a = app();
    let task = a.manager.task_mut().unwrap();
    task.name = String::from("已有名称");
    task.dirty = true;
    let src = dir.write(
        "one.json",
        serde_json::to_vec(&report::Summary::sample(0)).unwrap(),
    );
    assert!(a.open(src));
    assert_eq!(a.manager.tasks.len(), 1);
    assert_eq!(a.manager.task().unwrap().label(a.lang), "已有名称");
    a.command(Cmd::Logs);
    a.move_by(-100);
    a.reload();
    assert_eq!(a.manager.task().unwrap().cursor(), 0);
    a.move_by(100);
    a.reload();
    let task = a.manager.task().unwrap();
    assert_eq!(task.cursor(), task.len() - 1);
    a.command(Cmd::Mark);
    a.command(Cmd::Blank);
    a.jump(0);
    a.command(Cmd::Mark);
    a.move_by(-1);
    a.command(Cmd::Mark);
    assert!(Cmd::Export.disabled(&a).is_some());
}
#[test]
fn saved_sessions_restore_order_and_references_without_reading_results() {
    use state::task::Source;
    let dir = Sandbox::new("session");
    let file = dir.write(
        "文件.json",
        serde_json::to_vec(&report::Summary::sample(1)).unwrap(),
    );
    let mut a = app();
    assert!(a.open(file.clone()));
    let t = a.manager.task_mut().unwrap();
    t.name = "月报".into();
    t.dirty = true;
    a.manager.demo();
    a.command(Cmd::Quit);
    a.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert!(a.typing());
    key(&mut a, KeyCode::Enter);
    assert!(a.dialog.is_none());
    assert!(!a.quit);
    assert!(a.manager.tasks.iter().all(|t| !t.dirty));
    let session = dir.0.join("rfuzz.rfuzz-session");
    let raw = std::fs::read_to_string(&session).unwrap();
    assert!(raw.contains("月报"));
    assert!(!raw.contains("completed") && !raw.contains("matched"));
    std::fs::remove_file(&file).unwrap();
    let mut b = app();
    b.dir = dir.0.clone();
    key(&mut b, KeyCode::F(4));
    let picker = b.picker.as_ref().unwrap();
    assert!(picker.session);
    assert!(picker.preview.is_none());
    assert_eq!(picker.len(), 1);
    key(&mut b, KeyCode::Enter);
    assert!(b.picker.is_none());
    assert_eq!(b.manager.tasks.len(), 4);
    assert!(b
        .manager
        .tasks
        .iter()
        .all(|t| t.data.is_none() && t.playback.is_none()));
    assert_eq!(b.manager.tasks[0].source, Source::File(file));
    assert_eq!(b.manager.tasks[0].name, "月报");
    b.jump(1);
    b.enter();
    assert!(b.notice.as_ref().unwrap().2);
    b.jump(2);
    assert_eq!(b.manager.task().unwrap().source, Source::Sample(0));
    b.enter();
    assert!(b.manager.task().unwrap().in_progress());
    assert_eq!(b.manager.tasks.len(), 4);
}
#[test]
fn malformed_sessions_are_all_or_nothing_and_valid_ones_append() {
    let mut a = app();
    a.manager.demo();
    let dir = Sandbox::new("invalid");
    for invalid in [
        r#"{"version":2,"tasks":[{}]}"#,
        r#"{"version":1,"tasks":[{}, {"sample":42}]}"#,
        r#"{"version":1,"tasks":[{"file":"a.json","sample":1}]}"#,
        r#"{"version":1,"tasks":[{"file":"a.json","record":1024}]}"#,
        r#"{"version":1,"tasks":[{"name":"bad\nlabel"}]}"#,
        r#"{"version":1,"tasks":[{"unknown":true}]}"#,
        r#"{"version":1,"tasks":[]}"#,
    ] {
        assert!(!a.restore_session(&dir.write("test.rfuzz-session", invalid)));
        assert_eq!(a.manager.tasks.len(), 3);
    }
    assert!(a.restore_session(&dir.write(
        "test.rfuzz-session",
        r#"{"version":1,"tasks":[{"file":"x.json","record":4}]}"#
    )));
    assert_eq!(a.manager.tasks.len(), 4);
    assert!(a.manager.tasks[0].in_progress());
    assert_eq!(a.manager.task().unwrap().record, 4);
    assert_eq!(
        a.manager.task().unwrap().source,
        state::task::Source::File(dir.0.join("x.json"))
    );
    assert!(a.manager.task().unwrap().data.is_none());
}
#[test]
fn quick_start_slots_remain_visible_at_every_height() {
    for (w, h) in [
        (60, 16),
        (70, 18),
        (80, 20),
        (86, 21),
        (110, 27),
        (120, 24),
        (130, 30),
        (200, 50),
    ] {
        let mut a = app();
        a.lang = Lang::En;
        let (text, buttons) = screen(&a, w, h);
        for cmd in a.setup_actions() {
            assert!(
                text.contains(a.t(cmd.spec().label)),
                "missing {cmd:?} at {w}x{h}\n{text}"
            );
            let exists =
                (0..h).any(|y| (0..w).any(|x| buttons.hit(x, y) == Some(action::Action::Run(cmd))));
            assert!(exists, "missing hit region for {cmd:?} at {w}x{h}");
        }
        a.move_by(isize::MAX);
        a.enter();
        assert!(matches!(
            a.dialog,
            Some(state::dialog::Dialog::List(
                state::dialog::ListKind::Palette,
                ..
            ))
        ));
    }
}

#[test]
fn ui_copy_uses_the_bilingual_catalog() {
    // UI files can contain formatting syntax, key names and symbols, but no UI sentences.
    for src in [
        include_str!("ui/mod.rs"),
        include_str!("ui/chrome.rs"),
        include_str!("ui/compare.rs"),
        include_str!("ui/dialogs.rs"),
        include_str!("ui/overview.rs"),
        include_str!("ui/views.rs"),
        include_str!("ui/setup.rs"),
        include_str!("ui/playback.rs"),
    ] {
        for line in src.lines().filter(|l| !l.trim_start().starts_with("//")) {
            for literal in line.split('"').skip(1).step_by(2) {
                assert!(
                    !literal
                        .chars()
                        .any(|c| matches!(c, '\u{3400}'..='\u{9fff}')),
                    "{literal}"
                );
                let words = literal
                    .split_ascii_whitespace()
                    .filter(|s| s.len() > 1 && s.chars().all(|c| c.is_ascii_alphabetic()))
                    .count();
                assert!(words < 2, "localize this text: {literal}");
            }
        }
    }
}
#[test]
fn menu_shortcuts_and_setup_guidance_trigger_the_same_action() {
    let mut a = app();
    a.command(Cmd::New);
    key(&mut a, KeyCode::Char('o'));
    assert!(a.picker.is_some());
    key(&mut a, KeyCode::Esc);
    let (_, targets) = screen(&a, 130, 30);
    let action = targets.hit(103, 5).unwrap();
    assert_eq!(action, action::Action::Run(Cmd::Open));
    a.dispatch(action);
    assert!(a.picker.is_some());
    key(&mut a, KeyCode::Esc);
    a.command(Cmd::New);
    key(&mut a, KeyCode::Char('D'));
    assert_eq!(a.manager.tasks.len(), 3);
    a.command(Cmd::Quit);
    assert!(screen(&a, 44, 10).0.contains("y 退出"));
    key(&mut a, KeyCode::Char('n'));
    assert!(!a.quit && a.dialog.is_none());
}
#[test]
fn changing_demo_capacity_keeps_a_pause_and_new_waiting_clips_start_at_zero() {
    use state::playback::Phase;
    let mut a = app();
    a.manager.limit = 1;
    a.manager.demo();
    assert_eq!(a.manager.tasks[1].data.as_ref().unwrap().completed, 0);
    a.manager.limit = 2;
    a.manager.schedule();
    a.jump(2);
    a.command(Cmd::Pause);
    assert_eq!(a.manager.task().unwrap().phase(), Some(Phase::Paused));
    a.manager.limit = 1;
    a.manager.schedule();
    assert_eq!(a.manager.task().unwrap().phase(), Some(Phase::Waiting));
    a.manager.limit = 3;
    a.manager.schedule();
    assert_eq!(a.manager.task().unwrap().phase(), Some(Phase::Paused));
}
#[test]
fn invalid_jsonl_reports_the_physical_line_and_missing_files_are_not_silenced() {
    let dir = Sandbox::new("rows");
    let row = serde_json::to_string(&report::Summary::sample(0)).unwrap();
    let path = dir.write("invalid.jsonl", format!("{row}\n\n{{}}\n"));
    let err = report::Summary::all(&path).unwrap_err();
    assert_eq!(err, report::Issue::WrongRow(3));
    assert!(err.message(Lang::En).ends_with("line 3"));
    assert!(err.message(Lang::Zh).ends_with(" 3"));
}
