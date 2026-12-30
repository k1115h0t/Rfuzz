//! Some Windows terminals deliver pasted paths as individual key presses.
//! Buffer only a short burst so letters in a path never act as menu shortcuts.
use std::collections::VecDeque;
use std::io;
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

use super::picker::MAX_INPUT;

#[derive(Default)]
pub(super) struct Input {
    pending: VecDeque<Event>,
}

fn printable(event: &Event) -> Option<char> {
    let Event::Key(key) = event else { return None };
    if key.kind != KeyEventKind::Press
        || key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return None;
    }
    match key.code {
        KeyCode::Char(c) if !c.is_control() => Some(c),
        _ => None,
    }
}

fn newline(event: &Event) -> bool {
    matches!(event, Event::Key(key) if key.code == KeyCode::Enter && key.kind == KeyEventKind::Press)
}

impl Input {
    pub fn poll(&self, timeout: Duration) -> io::Result<bool> {
        if !self.pending.is_empty() {
            return Ok(true);
        }
        event::poll(timeout)
    }
    pub fn read(&mut self, typing: bool) -> io::Result<Event> {
        if let Some(event) = self.pending.pop_front() {
            return Ok(event);
        }
        let first = event::read()?;
        if !cfg!(windows) || printable(&first).is_none() {
            return Ok(first);
        }
        self.pending.push_back(first);
        // A physical key may be followed by its release before the next character.
        while event::poll(Duration::from_millis(4))? {
            let ev = event::read()?;
            if matches!(&ev, Event::Key(k) if k.kind == KeyEventKind::Release) {
                continue;
            }
            let stop = printable(&ev).is_none() && !newline(&ev);
            // Drop the tail of an oversized burst instead of replaying it as keys.
            if stop || self.pending.len() <= MAX_INPUT {
                self.pending.push_back(ev);
            }
            if stop {
                break;
            }
        }
        Ok(self.take_burst(typing))
    }

    fn take_burst(&mut self, typing: bool) -> Event {
        let mut text = String::new();
        let mut count = 0;
        for event in &self.pending {
            if let Some(c) = printable(event) {
                text.push(c);
            } else if newline(event) {
                text.push('\n');
            } else {
                break;
            }
            count += 1;
        }
        // Keep rapid navigation keys and a single key followed by Enter intact.
        if text.trim_end_matches('\n').chars().count() > 1
            && (typing || text.contains(['.', '\\', '/', '"', ':']) || text.len() > MAX_INPUT)
        {
            // Treat an appended line ending as text, never implicit confirmation.
            self.pending.drain(..count);
            Event::Paste(text)
        } else {
            self.pending.pop_front().expect("read buffered a key")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyEvent;

    fn events(text: &str) -> Input {
        let pending = text
            .chars()
            .map(|c| {
                let key = if c == '\n' {
                    KeyCode::Enter
                } else {
                    KeyCode::Char(c)
                };
                Event::Key(KeyEvent::new(key, KeyModifiers::NONE))
            })
            .collect();
        Input { pending }
    }

    #[test]
    fn path_bursts_never_activate_shortcuts_or_confirm_themselves() {
        for path in ["q.json", "\"C:\\view\\当前 1.json\"\n", "./a.json\nb.json"] {
            let mut stream = events(path);
            assert_eq!(stream.take_burst(false), Event::Paste(path.into()));
            assert!(stream.pending.is_empty());
        }
    }

    #[test]
    fn separate_shortcuts_and_navigation_are_replayed_in_order() {
        let mut stream = events("jk\n");
        assert_eq!(printable(&stream.take_burst(false)), Some('j'));
        assert_eq!(printable(&stream.take_burst(false)), Some('k'));
        assert!(newline(&stream.take_burst(false)));
        assert_eq!(events("abc").take_burst(true), Event::Paste("abc".into()));
    }
}
