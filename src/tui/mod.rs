mod action;
mod i18n;
mod input;
#[cfg(test)]
mod interaction;
mod keymap;
mod manager;
mod picker;
mod report;
mod runtime;
mod state;
mod ui;

use std::env;
use std::io::{self, IsTerminal};
use std::path::PathBuf;

use anyhow::{bail, Result};
use clap::Parser;
use ratatui::crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event,
    KeyEventKind, MouseEventKind,
};
use ratatui::crossterm::execute;

use i18n::Lang;
use state::app::App;
use std::time::{Duration, Instant};
use ui::theme::Mode;

#[derive(Debug, Parser)]
#[command(
    name = "rfuzz tui",
    about = "多任务交互式工作台 / Multi-task interactive workbench",
    after_help = ": 命令 / Commands   ? 帮助 / Help   L 语言 / Language   Q 退出 / Quit"
)]
struct Args {
    /// 界面语言，默认跟随系统 / Interface language (system by default)
    #[arg(long, value_enum)]
    lang: Option<Lang>,
    /// 终端配色 / Terminal theme
    #[arg(long, value_enum, default_value_t = Mode::Auto)]
    theme: Mode,
    /// 使用 ASCII 符号 / Use ASCII symbols
    #[arg(long)]
    ascii: bool,
    /// 同时运行任务数上限 / Maximum concurrent running tasks
    #[arg(long,default_value_t=3,value_parser=clap::value_parser!(u8).range(1..=16))]
    max_running: u8,
    /// 载入三份内置演示 / Show three local demo tasks
    #[arg(long, conflicts_with_all = ["file", "open"])]
    demo: bool,
    /// 在总览中打开结果或摘要 / Open results or summaries in the overview
    #[arg(long, num_args = 1.., conflicts_with = "file")]
    open: Vec<PathBuf>,
    /// 恢复任务草稿会话 / Restore task drafts session
    #[arg(long, conflicts_with_all = ["file", "demo", "open"])]
    session: Option<PathBuf>,
    /// 预填 CLI 参数后弹出启动确认 / Prompt to start after seeding CLI args
    #[arg(long)]
    autostart: bool,
    /// 本地摘要或 JSONL / Local JSON or JSONL file
    file: Option<PathBuf>,
    /// 对比基准 / Baseline for comparison
    #[arg(requires = "file")]
    baseline: Option<PathBuf>,
    /// 预填任务的 CLI 参数（跟在 -- 后，或直接传 rfuzz CLI 参数）/ CLI flags to prefill a task draft
    #[arg(last = true)]
    cli_args: Vec<String>,
}

fn split_tui_and_cli_args(raw: Vec<std::ffi::OsString>) -> Vec<std::ffi::OsString> {
    let mut out = Vec::with_capacity(raw.len() + 1);
    let mut iter = raw.into_iter().peekable();
    if let Some(first) = iter.next() {
        out.push(first);
    }
    let mut saw_double_dash = false;
    while let Some(arg) = iter.next() {
        if saw_double_dash {
            out.push(arg);
            continue;
        }
        let s = arg.to_string_lossy();
        if s == "--" {
            saw_double_dash = true;
            out.push(arg);
            continue;
        }
        let is_tui_flag = matches!(
            s.as_ref(),
            "--lang"
                | "--theme"
                | "--ascii"
                | "--max-running"
                | "--demo"
                | "--open"
                | "--session"
                | "--autostart"
                | "-h"
                | "--help"
                | "-V"
                | "--version"
        ) || s.starts_with("--lang=")
            || s.starts_with("--theme=")
            || s.starts_with("--max-running=")
            || s.starts_with("--session=");
        if s.starts_with('-') && !is_tui_flag {
            saw_double_dash = true;
            out.push("--".into());
            out.push(arg);
            continue;
        }
        out.push(arg);
    }
    out
}

pub(crate) fn requested() -> bool {
    match env::args_os().nth(1) {
        Some(first) => first == "tui" || first == "--tui",
        None => io::stdin().is_terminal() && io::stdout().is_terminal(),
    }
}
fn interactive() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}
pub(crate) fn run() -> Result<()> {
    let raw: Vec<std::ffi::OsString> = if requested() {
        std::iter::once("rfuzz tui".into())
            .chain(env::args_os().skip(2))
            .collect()
    } else {
        env::args_os().collect()
    };
    let args = Args::parse_from(split_tui_and_cli_args(raw));
    let lang = args.lang.unwrap_or_else(Lang::detect);
    if !interactive() {
        bail!("{}", lang.t(i18n::TERMINAL));
    }
    let cwd = env::current_dir()?;
    let mut app = App::new(lang, args.theme, args.ascii, cwd.clone());
    app.manager.limit = usize::from(args.max_running);
    if let Some(path) = args.session {
        app.restore_session(&cwd.join(path));
    }
    if !args.cli_args.is_empty() {
        app.seed_from_cli_args(&args.cli_args, args.autostart);
    }
    if args.demo {
        app.manager.demo()
    }
    if !args.open.is_empty() {
        let mut error = None;
        for path in args.open {
            if !app.open(cwd.join(path)) && error.is_none() {
                error = app.notice.take();
            }
        }
        if let Some((msg, _, _)) = error {
            app.now = Instant::now();
            app.notify(msg, true)
        }
        app.jump(0)
    }
    if let Some(path) = args.file {
        if app.open(cwd.join(path)) {
            if let Some(base) = args.baseline {
                if let Some(active) = app.manager.active {
                    app.pending_baseline = Some(active);
                    if !app.open(cwd.join(base)) {
                        app.pending_baseline = None;
                    }
                    app.jump(0);
                    app.manager.row = 0;
                } else {
                    app.fail(i18n::ONE_BASE)
                }
            }
        }
    }
    let result = run_terminal(&mut app);
    let restore = ratatui::try_restore();
    result?;
    restore?;
    Ok(())
}
struct InputGuard;
impl Drop for InputGuard {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableMouseCapture, DisableBracketedPaste);
    }
}
fn run_terminal(app: &mut App) -> Result<()> {
    let mut terminal = ratatui::try_init()?;
    let _guard = InputGuard;
    execute!(io::stdout(), EnableBracketedPaste, EnableMouseCapture)?;
    let mut input = input::Input::default();
    let mut targets = ui::Targets::default();
    let mut dirty = true;
    while !app.quit {
        dirty |= app.tick(Instant::now());
        if dirty {
            terminal.draw(|frame| ui::render(frame, app, &mut targets))?;
            dirty = false;
        }
        let active = app.manager.tasks.iter().any(|t| {
            t.phase() == Some(state::playback::Phase::Playing) || t.is_live_active()
        });
        if !input.poll(Duration::from_millis(if active { 16 } else { 50 }))? {
            continue;
        }
        app.now = Instant::now();
        match input.read(app.typing())? {
            Event::Key(k) if k.kind != KeyEventKind::Release => app.key(k),
            Event::Mouse(e)
                if matches!(
                    e.kind,
                    MouseEventKind::Down(_) | MouseEventKind::ScrollDown | MouseEventKind::ScrollUp
                ) =>
            {
                app.mouse(e, &targets)
            }
            Event::Paste(s) => app.paste(&s),
            Event::Resize(..) => {}
            _ => continue,
        }
        dirty = true;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tui_accepts_own_flags_and_forwards_cli_args() {
        let raw = ["tui", "-u", "https://example.com/FUZZ", "--rate", "1"]
            .into_iter()
            .map(std::ffi::OsString::from)
            .collect();
        let seeded = Args::try_parse_from(split_tui_and_cli_args(raw)).unwrap();
        assert_eq!(
            seeded.cli_args,
            vec!["-u", "https://example.com/FUZZ", "--rate", "1"]
        );
        assert!(Args::try_parse_from(["tui", "--demo", "a.json"]).is_err());
        let args = Args::try_parse_from([
            "tui", "--ascii", "--theme", "light", "--open", "a.json", "b.json",
        ])
        .unwrap();
        assert!(args.ascii && args.open.len() == 2);
    }
}
