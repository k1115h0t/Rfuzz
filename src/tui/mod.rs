mod action;
mod i18n;
mod input;
#[cfg(test)]
mod interaction;
mod keymap;
mod manager;
mod picker;
mod report;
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
    about = "本地摘要工作台 / Offline summary workspace",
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
    /// 同时播放的内置演示数 / Maximum simultaneous sample animations
    #[arg(long,default_value_t=3,value_parser=clap::value_parser!(u8).range(1..=16))]
    max_running: u8,
    /// 三份内置演示 / Show three fictional local samples
    #[arg(long, conflicts_with_all = ["file", "open"])]
    demo: bool,
    /// 在总览中打开摘要 / Open summaries in the overview
    #[arg(long, num_args = 1.., conflicts_with = "file")]
    open: Vec<PathBuf>,
    /// 只恢复离线草稿 / Restore offline drafts only
    #[arg(long, conflicts_with_all = ["file", "demo", "open"])]
    session: Option<PathBuf>,
    /// 本地摘要 / Local JSON or JSONL summary
    file: Option<PathBuf>,
    /// 对比基准 / Baseline for comparison
    #[arg(requires = "file")]
    baseline: Option<PathBuf>,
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
    let args = if requested() {
        Args::parse_from(std::iter::once("rfuzz tui".into()).chain(env::args_os().skip(2)))
    } else {
        Args::parse()
    };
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
        let active = app
            .manager
            .tasks
            .iter()
            .any(|t| t.phase() == Some(state::playback::Phase::Playing));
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
    fn arguments_are_isolated() {
        assert!(Args::try_parse_from(["tui", "--rate", "1"]).is_err());
        assert!(Args::try_parse_from(["tui", "--demo", "a.json"]).is_err());
        let args = Args::try_parse_from([
            "tui", "--ascii", "--theme", "light", "--open", "a.json", "b.json",
        ])
        .unwrap();
        assert!(args.ascii && args.open.len() == 2);
    }
}
