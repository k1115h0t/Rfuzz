//! Shared by keyboard dispatch, contextual hints, palette, help and mouse targets.
use super::{
    i18n::{self as m, Label, Lang},
    state::{
        app::App,
        task::{Source, Tab},
    },
};

macro_rules! registry {
    ($($id:ident, $scope:ident, $label:ident, $short:ident, $key:literal $(|$alt:literal)*;)+) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq)]
        pub enum Cmd {$($id,)+}
        impl Cmd {
            pub const ALL: &'static [Self]=&[$(Self::$id,)+];
            pub fn spec(self)->Spec{
                match self {$(Self::$id=>Spec{scope:m::$scope,label:m::$label,short:m::$short,keys:&[$key,$($alt,)*]},)+}
            }
            pub fn by_key(key:&str)->Option<Self>{
                match key { $($key $(|$alt)* => Some(Self::$id),)+ _=>None }
            }
        }
    }
}

pub struct Spec {
    pub scope: Label,
    pub label: Label,
    pub short: Label,
    pub keys: &'static [&'static str],
}
registry! {
    New, GLOBAL, NEW, SHORT_NEW, "Ctrl+N"|"n";
    Open, GLOBAL, OPEN, ENTER, "o"|"Ctrl+O";
    Path, GLOBAL, PATH, SHORT_PATH, "p"|"Ctrl+V";
    Demo, GLOBAL, DEMO, SAMPLE, "D";
    Overview, GLOBAL, OVERVIEW, OVERVIEW, "0"|"Alt+0";
    Palette, GLOBAL, PALETTE, PALETTE, ":"|"Ctrl+P";
    Help, GLOBAL, HELP, HELP, "?"|"F1";
    Language, GLOBAL, LANGUAGE, SHORT_LANG, "l"|"L";
    Theme, GLOBAL, THEME, SHORT_THEME, "t"|"T";
    Ascii, GLOBAL, ASCII, ASCII, "A";
    Collapse, GLOBAL, COLLAPSE, COLLAPSE, "\\";
    PauseAll, GLOBAL, PAUSE_ALL, PAUSE_ALL, "P";
    SaveSession, GLOBAL, SAVE_SESSION, SAVE_SHORT, "Ctrl+S";
    LoadSession, GLOBAL, RESTORE_SESSION, RESTORE_SHORT, "F4";
    Limit, GLOBAL, LIMIT, LIMIT, "F8";
    Export, TASK, EXPORT, SHORT_EXPORT, "e";
    Compare, OVERVIEW, COMPARE, SHORT_COMPARE, "d";
    Mark, OVERVIEW, MARK, MARK_SHORT, "m";
    SortNext, OVERVIEW, SORT, SORT_SHORT, ">";
    SortPrev, OVERVIEW, SORT_BACK, SORT_SHORT, "<";
    Quit, GLOBAL, QUIT, QUIT, "q"|"Q"|"Ctrl+C";
    Blank, TASK, BLANK, BLANK, "N";
    Clone, TASK, CLONE, CLONE, "c";
    Rename, TASK, RENAME, SHORT_RENAME, "F2";
    Reload, TASK, RELOAD, SHORT_RELOAD, "r";
    Remove, TASK, REMOVE, SHORT_REMOVE, "x"|"Del";
    Undo, TASK, UNDO, UNDO, "u";
    Up, TASK, UP, UP, "Shift+Up";
    Down, TASK, DOWN, DOWN, "Shift+Down";
    Menu, TASK, MENU, MENU, ".";
    Pause, TASK, PAUSE, SHORT_PAUSE, "Space";
    Stop, TASK, STOP, SHORT_STOP, "s";
    PlaySample, TASK, PLAY_SAMPLE, PLAY_SHORT, "F5";
    DryRun, TASK, DRY_RUN, DRY_RUN, "F6";
    ImportCmd, TASK, IMPORT_CMD, IMPORT_CMD, "i";
    CopyCmd, TASK, COPY_CMD, COPY_CMD, "y";
    FilterHits, TASK, FILTER_HITS, FILTER_HITS, "/";
    GroupHits, TASK, GROUP_HITS, GROUP_HITS, "g";
    HideSimilar, TASK, HIDE_SIMILAR, HIDE_SIMILAR, "X";
    CopyCurl, TASK, COPY_CURL, COPY_CURL, "C";
    CopyUrl, TASK, COPY_URL, COPY_URL, "U";
    ZoomDetail, TASK, ZOOM_DETAIL, ZOOM_DETAIL, "z";
    TemplateDir, GLOBAL, TEMPLATE_DIR, TEMPLATE_DIR, "F7";
    TemplateParam, GLOBAL, TEMPLATE_PARAM, TEMPLATE_PARAM, "F9";
    Restart, TASK, RESTART, RESTART, "R";
    Faster, TASK, FASTER, FASTER, "+"|"=";
    Slower, TASK, SLOWER, SLOWER, "-";
    Setup, NAV, SETUP, SETUP, "1";
    Results, NAV, RESULTS, RESULTS, "2";
    Errors, NAV, ERRORS, ERRORS, "3";
    Logs, NAV, LOGS, LOGS, "4";
    Previous, NAV, PREVIOUS, PREVIOUS, "[";
    Next, NAV, NEXT, NEXT, "]";
    Focus, NAV, FOCUS, SHORT_FOCUS, "Tab"|"Shift+Tab";
    Enter, NAV, ENTER, ENTER, "Enter";
    Back, NAV, BACK, BACK, "Esc";
    Move, NAV, MOVE, MOVE, "Up/Down"|"j/k";
}

impl Cmd {
    pub fn tab(self) -> Option<Tab> {
        match self {
            Self::Setup => Some(Tab::Setup),
            Self::Results => Some(Tab::Results),
            Self::Errors => Some(Tab::Errors),
            Self::Logs => Some(Tab::Logs),
            _ => None,
        }
    }
    pub fn disabled(self, a: &App) -> Option<Label> {
        use Cmd::*;
        let current = a.manager.task();
        match self {
            Export
                if current.is_none()
                    || a.manager.tasks.iter().any(|t| {
                        t.data.is_none() && t.live.is_none() && a.manager.in_selection(t.id)
                    }) =>
            {
                Some(m::NO_EXPORT)
            }
            SaveSession if current.is_none() => Some(m::NO_TASK),
            Compare => a.compare_disabled(),
            Mark | SortNext | SortPrev
                if a.manager.active.is_some()
                    && !current.is_some_and(|t| t.live.is_some() && t.tab == Tab::Results) =>
            {
                Some(m::ONLY_OVERVIEW)
            }
            Mark if current.is_none() => Some(m::NO_TASK),
            PlaySample
                if !current.is_some_and(|t| {
                    (matches!(t.source, Source::Sample(_)) && t.playback.is_none())
                        || (!t.is_frozen() && !t.form.is_empty())
                }) =>
            {
                Some(m::SAMPLE_DRAFT_ONLY)
            }
            DryRun if !current.is_some_and(|t| !t.form.is_empty()) => Some(m::NO_TASK),
            CopyCmd if !current.is_some_and(|t| !t.form.is_empty()) => Some(m::NO_TASK),
            FilterHits | GroupHits | HideSimilar | CopyCurl | CopyUrl | ZoomDetail
                if !current.is_some_and(|t| t.live.is_some() && t.tab == Tab::Results) =>
            {
                Some(m::NO_DATA)
            }
            PauseAll
                if !a
                    .manager
                    .tasks
                    .iter()
                    .any(|t| t.in_progress() || t.is_live_active()) =>
            {
                Some(m::PLAY_FIRST)
            }
            Pause | Stop if a.manager.active.is_none() && !a.manager.marks.is_empty() => {
                let mut tasks = a
                    .manager
                    .tasks
                    .iter()
                    .filter(|t| a.manager.marks.contains(&t.id));
                if tasks
                    .clone()
                    .any(|t| t.playback.is_none() && t.live.is_none() && t.queued_config.is_none())
                {
                    Some(m::CONFLICT)
                } else if !tasks.any(|t| {
                    (t.in_progress() || t.is_live_active())
                        && (self == Stop || t.status() != m::WAITING)
                }) {
                    Some(m::PLAY_FIRST)
                } else {
                    None
                }
            }
            Pause if current.is_some_and(|t| t.status() == m::WAITING) => Some(m::WAIT_TURN),
            Pause | Stop | Faster | Slower | Restart
                if current.is_none_or(|t| {
                    t.playback.is_none() && t.live.is_none() && t.queued_config.is_none()
                }) =>
            {
                Some(m::DEMO_ONLY)
            }
            Pause | Stop | Faster | Slower
                if !current.is_some_and(|t| t.in_progress() || t.is_live_active()) =>
            {
                Some(m::PLAY_FIRST)
            }
            Undo if !a.manager.can_undo(a.now) => Some(m::NO_UNDO),
            Undo => None,
            _ if current.is_none()
                && (self.spec().scope == m::TASK && self != Blank
                    || self.tab().is_some()
                    || matches!(self, Previous | Next)) =>
            {
                Some(m::NO_TASK)
            }
            Reload
                if !current.is_some_and(|t| {
                    matches!(t.source, Source::File(_))
                        || (t.live.is_some() && t.tab == Tab::Results)
                }) =>
            {
                Some(m::LOCAL_ONLY)
            }
            Up if a.manager.current() == 0 => Some(m::EDGE),
            Down if a.manager.current() + 1 >= a.manager.tasks.len() => Some(m::EDGE),
            _ => None,
        }
    }
    pub fn key(self) -> &'static str {
        self.spec().keys[0]
    }
    pub fn matches(self, query: &str) -> Option<usize> {
        let spec = self.spec();
        let q = query.to_lowercase();
        let mut score = None;
        for s in [Lang::Zh, Lang::En].map(|l| {
            format!(
                "{} {} {}",
                l.t(spec.scope),
                l.t(spec.label),
                spec.keys.join(" ")
            )
        }) {
            let lower = s.to_lowercase();
            let rank = if q.is_empty() {
                0
            } else if lower.contains(&q) {
                1
            } else {
                let mut it = lower.chars();
                if !q.chars().all(|c| it.any(|x| x == c)) {
                    continue;
                }
                2
            };
            score = Some(rank.min(score.unwrap_or(rank)));
        }
        score
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Run(Cmd),
    Jump(usize),
    Swap,
    Sort(super::state::overview::Column),
    MarkRow(usize),
    Select(usize),
    MenuRow(usize),
    File(usize),
    Move(isize),
    Parent,
    Filter,
    TypePath,
    Accept,
    Dismiss,
    Choice(usize),
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcut_registry_has_no_collisions() {
        let mut seen = std::collections::HashSet::new();
        for &cmd in Cmd::ALL {
            for &key in cmd.spec().keys {
                assert!(seen.insert(key), "{key}");
                assert_eq!(Cmd::by_key(key), Some(cmd));
            }
        }
    }
}
