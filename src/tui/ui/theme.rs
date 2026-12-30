use super::super::i18n::{self as m, Label};
use ratatui::style::{Color, Modifier, Style};
use std::env;

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Mode {
    Auto,
    Dark,
    Light,
}

impl Mode {
    pub fn label(self) -> Label {
        match self {
            Self::Auto => m::AUTO,
            Self::Dark => m::DARK,
            Self::Light => m::LIGHT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    Mono,
    Ansi,
    Rgb,
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub mode: Mode,
    pub depth: Depth,
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    pub accent: Color,
    pub select_bg: Color,
    pub ok: Color,
    pub info: Color,
    pub warn: Color,
    pub bad: Color,
    pub err: Color,
    light: bool,
}

impl Theme {
    pub fn detect(mode: Mode) -> Self {
        let term = env::var("COLORTERM").unwrap_or_default().to_lowercase();
        let depth = if env::var_os("NO_COLOR").is_some() {
            Depth::Mono
        } else if term.contains("truecolor") || term.contains("24bit") {
            Depth::Rgb
        } else {
            Depth::Ansi
        };
        Self::new(mode, depth, &env::var("COLORFGBG").unwrap_or_default())
    }
    pub fn new(mode: Mode, depth: Depth, fgbg: &str) -> Self {
        use Color::*;
        let light = match mode {
            Mode::Light => true,
            Mode::Dark => false,
            Mode::Auto => fgbg
                .rsplit(';')
                .next()
                .and_then(|n| n.parse::<u8>().ok())
                .is_some_and(|n| n >= 7),
        };
        let [dim, faint, accent, select_bg, ok, info, warn, bad, err] = match (depth, light) {
            (Depth::Mono, _) => [Reset; 9],
            (Depth::Ansi, _) => [
                DarkGray, DarkGray, Blue, Reset, Green, Cyan, Yellow, Red, Magenta,
            ],
            (Depth::Rgb, true) => [
                Rgb(92, 99, 112),
                Rgb(200, 204, 212),
                Rgb(46, 91, 186),
                Rgb(220, 228, 245),
                Rgb(47, 125, 50),
                Rgb(11, 114, 133),
                Rgb(161, 92, 0),
                Rgb(192, 41, 59),
                Rgb(123, 63, 184),
            ],
            (Depth::Rgb, false) => [
                Rgb(122, 130, 148),
                Rgb(59, 66, 82),
                Rgb(122, 162, 247),
                Rgb(40, 48, 65),
                Rgb(158, 206, 106),
                Rgb(125, 207, 255),
                Rgb(224, 175, 104),
                Rgb(247, 118, 142),
                Rgb(187, 154, 247),
            ],
        };
        Self {
            mode,
            depth,
            text: Reset,
            dim,
            faint,
            accent,
            select_bg,
            ok,
            info,
            warn,
            bad,
            err,
            light,
        }
    }
    pub fn next(self) -> Self {
        let mode = if self.light { Mode::Dark } else { Mode::Light };
        Self::new(mode, self.depth, "")
    }
    pub fn selected(self) -> Style {
        let s = Style::default().add_modifier(Modifier::BOLD);
        match self.depth {
            Depth::Rgb => s.bg(self.select_bg),
            _ => s.add_modifier(Modifier::REVERSED),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn depth_and_auto_theme() {
        let dark = Theme::new(Mode::Auto, Depth::Rgb, "15;0");
        assert!(!dark.light);
        assert_eq!(
            dark.next().accent,
            Theme::new(Mode::Auto, Depth::Rgb, "0;15").accent
        );
        for d in [Depth::Mono, Depth::Ansi] {
            let theme = Theme::new(Mode::Light, d, "");
            assert_eq!(theme.text, Color::Reset);
            assert!(theme.selected().add_modifier.contains(Modifier::REVERSED));
        }
    }
}
