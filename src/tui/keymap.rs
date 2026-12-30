use super::action::{Action, Cmd};
use ratatui::crossterm::event::{KeyCode::*, KeyEvent, KeyModifiers as Mods};

pub fn navigation(k: KeyEvent, typing: bool) -> Option<isize> {
    if k.modifiers
        .intersects(Mods::CONTROL | Mods::ALT | Mods::SHIFT)
    {
        return None;
    }
    match k.code {
        Up => Some(-1),
        Down => Some(1),
        PageUp => Some(-8),
        PageDown => Some(8),
        Char('j') if !typing => Some(1),
        Char('k') if !typing => Some(-1),
        Home if !typing => Some(isize::MIN),
        End if !typing => Some(isize::MAX),
        _ => None,
    }
}
pub fn translate(k: KeyEvent) -> Option<Action> {
    if let Some(n) = navigation(k, false) {
        return Some(Action::Move(n));
    }
    let ctrl = k.modifiers.contains(Mods::CONTROL);
    let alt = k.modifiers.contains(Mods::ALT);
    let shift = k.modifiers.contains(Mods::SHIFT);
    let key = match k.code {
        Char(c) if alt && c.is_ascii_digit() => {
            return Some(Action::Jump((c as u8 - b'0') as usize))
        }
        Char(_) if alt => return None,
        Char(c) if ctrl => format!("Ctrl+{}", c.to_ascii_uppercase()),
        Char(' ') => "Space".into(),
        Char(c) => c.to_string(),
        Up if shift => "Shift+Up".into(),
        Down if shift => "Shift+Down".into(),
        BackTab => "Shift+Tab".into(),
        Tab => "Tab".into(),
        Esc => "Esc".into(),
        Enter => "Enter".into(),
        Delete => "Del".into(),
        F(n) => format!("F{n}"),
        _ => return None,
    };
    Cmd::by_key(&key).map(Action::Run)
}
