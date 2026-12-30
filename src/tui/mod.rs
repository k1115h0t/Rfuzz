//! An offline, read-only viewer. Its argument parser is separate from the CLI.
mod app;
mod input;
#[cfg(test)]
mod interaction;
mod picker;
mod report;
mod view;

use std::env;
use std::io::{self, IsTerminal};
use std::path::PathBuf;

use anyhow::{bail, Result};
use clap::{Parser, ValueEnum};
use ratatui::crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event,
    KeyEventKind, MouseEventKind,
};
use ratatui::crossterm::execute;

use app::App;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Lang {
    Zh,
    En,
}

impl Lang {
    fn detect() -> Self {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|k| env::var(k).ok().filter(|s| !s.is_empty()))
            .or_else(sys_locale::get_locale)
            .unwrap_or_default();
        Self::from_locale(&locale)
    }

    fn from_locale(locale: &str) -> Self {
        if locale
            .split(['_', '-', '.'])
            .next()
            .is_some_and(|code| code.eq_ignore_ascii_case("zh"))
        {
            Self::Zh
        } else {
            Self::En
        }
    }

    fn t(self, zh: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Zh => zh,
            Self::En => en,
        }
    }

    fn toggle(&mut self) {
        *self = match self {
            Self::Zh => Self::En,
            Self::En => Self::Zh,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "rfuzz tui",
    bin_name = "rfuzz tui",
    about = "离线查看和对比本地运行摘要 / View and compare local summaries offline",
    after_help = "L  切换语言 / Switch language    ?  帮助 / Help    Q  退出 / Quit"
)]
struct Args {
    /// 界面语言，默认跟随系统 / Interface language, defaults to system locale
    #[arg(long, value_enum)]
    lang: Option<Lang>,
    /// 使用内置示例 / Try the built-in example
    #[arg(long, conflicts_with_all = ["file", "baseline"])]
    demo: bool,
    /// 本地摘要 JSON / Local summary JSON
    file: Option<PathBuf>,
    /// 用于对比的基准摘要 / Baseline summary for comparison
    #[arg(requires = "file")]
    baseline: Option<PathBuf>,
}

fn interactive() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

pub(crate) fn requested() -> bool {
    match env::args_os().nth(1) {
        Some(first) => first == "tui" || first == "--tui",
        None => interactive(),
    }
}

pub(crate) fn run() -> Result<()> {
    let args = Args::parse_from(env::args_os().skip(1));
    let lang = args.lang.unwrap_or_else(Lang::detect);
    if !interactive() {
        bail!(
            "{}",
            lang.t(
                "请在交互式终端中打开摘要界面",
                "The summary viewer requires an interactive terminal"
            )
        );
    }
    let cwd = env::current_dir()?;
    let mut app = App::new(lang, cwd.clone());
    if args.demo {
        app.demo();
    } else if let Some(file) = args.file {
        app.open(cwd.join(file), false);
        if app.current.is_some() {
            if let Some(baseline) = args.baseline {
                app.open(cwd.join(baseline), true);
            }
        }
    }

    // Restore even if terminal setup, drawing or input fails. Ratatui also installs
    // a panic hook for the alternate screen. Input modes unwind independently.
    let result = run_terminal(&mut app);
    let restored = ratatui::try_restore();
    result?;
    restored?;
    Ok(())
}

struct InputGuard;

impl Drop for InputGuard {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableMouseCapture, DisableBracketedPaste);
    }
}

fn run_terminal(app: &mut App) -> io::Result<()> {
    let mut terminal = ratatui::try_init()?;
    let _input = InputGuard;
    execute!(io::stdout(), EnableBracketedPaste, EnableMouseCapture)?;
    let mut targets = view::Targets::default();
    let mut input = input::Input::default();
    loop {
        terminal.draw(|frame| view::render(frame, app, &mut targets))?;
        // Moving the pointer over the terminal should not redraw a static report.
        loop {
            let typing = app.picker.as_ref().is_some_and(picker::Picker::typing);
            let quit = match input.read(typing)? {
                Event::Key(key) if key.kind != KeyEventKind::Release => app.key(key),
                Event::Mouse(mouse)
                    if matches!(
                        mouse.kind,
                        MouseEventKind::Down(_)
                            | MouseEventKind::ScrollDown
                            | MouseEventKind::ScrollUp
                    ) =>
                {
                    targets.mouse(app, mouse)
                }
                Event::Resize(..) => break,
                Event::Paste(text) => {
                    app.paste(&text);
                    break;
                }
                _ => continue,
            };
            if quit {
                return Ok(());
            }
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_follows_locale_or_explicit_option() {
        for locale in ["zh", "zh_CN.UTF-8", "ZH-TW", "zh-Hans-CN"] {
            assert_eq!(Lang::from_locale(locale), Lang::Zh);
        }
        for locale in ["", "C.UTF-8", "en_GB", "fr", "zht"] {
            assert_eq!(Lang::from_locale(locale), Lang::En);
        }
        let args = Args::try_parse_from(["tui", "--lang", "zh", "当前.json", "old.json"]).unwrap();
        assert_eq!(args.lang, Some(Lang::Zh));
        assert_eq!(args.baseline, Some("old.json".into()));
    }

    #[test]
    fn viewer_arguments_are_isolated() {
        assert!(Args::try_parse_from(["tui", "--demo", "a.json"]).is_err());
        assert!(Args::try_parse_from(["tui", "--lang", "invalid"]).is_err());
        assert!(Args::try_parse_from(["tui", "--rate", "1"]).is_err());
    }
}
