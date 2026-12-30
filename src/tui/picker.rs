use ratatui::crossterm::event::KeyCode;
use std::fs;
use std::path::{Path, PathBuf};

use super::report::{check_path, Issue, Report, Summary};

const MAX_ENTRIES: usize = 4096;
pub(super) const MAX_INPUT: usize = 4096;

// A two-file comparison is staged until the baseline is confirmed. Keep the
// original picker so Back also restores its folder, filter and selection.
pub(super) enum Purpose {
    Open,
    Current,
    Second {
        current: Box<Report>,
        first: Box<Picker>,
    },
    Baseline(Option<PathBuf>),
}

impl Purpose {
    pub fn is_baseline(&self) -> bool {
        matches!(self, Self::Baseline(_) | Self::Second { .. })
    }

    pub fn current_path(&self) -> Option<&Path> {
        match self {
            Self::Second { current, .. } => current.path(),
            Self::Baseline(path) => path.as_deref(),
            _ => None,
        }
    }
}

pub(super) struct Picker {
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    pub selected: usize,
    pub truncated: bool,
    pub input: Option<String>,
    pub direct: bool,
    pub purpose: Purpose,
    pub preview: Option<Result<Summary, Issue>>,
    pub filter: Option<String>,
    pub cursor: usize,
    matches: Vec<usize>,
}

pub(super) struct Entry {
    pub path: PathBuf,
    pub is_dir: bool,
}

impl Picker {
    pub fn new(dir: PathBuf, purpose: Purpose) -> Self {
        Self {
            dir,
            entries: vec![],
            selected: 0,
            truncated: false,
            input: None,
            direct: false,
            purpose,
            preview: None,
            filter: None,
            cursor: 0,
            matches: Vec::new(),
        }
    }

    pub fn visit(&mut self, dir: &Path) -> Result<(), Issue> {
        check_path(dir)?;
        let mut entries = Vec::new();
        let mut truncated = false;
        for (index, item) in fs::read_dir(dir)?.enumerate() {
            if index == MAX_ENTRIES {
                truncated = true;
                break;
            }
            let Ok(item) = item else { continue };
            let Ok(kind) = item.file_type() else { continue };
            if kind.is_dir() || (kind.is_file() && is_json(&item.path())) {
                entries.push(Entry {
                    path: item.path(),
                    is_dir: kind.is_dir(),
                });
            }
        }
        entries.sort_by_cached_key(|item| {
            (
                item.is_dir,
                item.path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase(),
            )
        });
        let previous = if dir == self.dir {
            self.entry(self.selected).map(|e| e.path.as_path())
        } else {
            Some(self.dir.as_path())
        };
        self.selected = entries
            .iter()
            .position(|e| Some(e.path.as_path()) == previous)
            .or_else(|| {
                entries.iter().position(|e| {
                    e.path
                        .file_name()
                        .is_some_and(|name| name.eq_ignore_ascii_case("summary.json"))
                })
            })
            .unwrap_or(0);
        if let Some(current) = self.purpose.current_path() {
            if entries
                .get(self.selected)
                .is_some_and(|e| e.path == current)
            {
                if let Some(i) = entries.iter().position(|e| !e.is_dir && e.path != current) {
                    self.selected = i;
                }
            }
        }
        self.dir = dir.to_owned();
        self.entries = entries;
        self.truncated = truncated;
        self.input = None;
        self.direct = false;
        self.filter = None;
        self.cursor = 0;
        self.matches.clear();
        self.load_preview();
        Ok(())
    }

    pub fn len(&self) -> usize {
        if self.filter.is_some() {
            self.matches.len()
        } else {
            self.entries.len()
        }
    }

    pub fn entry(&self, index: usize) -> Option<&Entry> {
        let index = if self.filter.is_some() {
            *self.matches.get(index)?
        } else {
            index
        };
        self.entries.get(index)
    }

    pub fn set_filter(&mut self, query: Option<String>) {
        let old = self.entry(self.selected).map(|entry| entry.path.clone());
        self.matches.clear();
        if let Some(pattern) = &query {
            let pattern = pattern.to_lowercase();
            for (i, entry) in self.entries.iter().enumerate() {
                let name = entry.path.file_name().unwrap_or_default().to_string_lossy();
                if name.to_lowercase().contains(&pattern) {
                    self.matches.push(i);
                }
            }
        }
        self.filter = query;
        self.cursor = self.filter.as_ref().map_or(0, |s| self.cursor.min(s.len()));
        self.selected = (0..self.len())
            .find(|&i| self.entry(i).is_some_and(|e| Some(&e.path) == old.as_ref()))
            .unwrap_or(0);
        if old.as_ref() != self.entry(self.selected).map(|e| &e.path) {
            self.load_preview();
        }
    }

    fn load_preview(&mut self) {
        // Read only the highlighted file, once per selection. Rendering never does I/O.
        self.preview = self
            .entry(self.selected)
            .filter(|e| !e.is_dir)
            .map(|e| Report::open(e.path.clone()).map(|r| r.summary));
    }

    pub fn select(&mut self, index: usize) {
        let index = index.min(self.len().saturating_sub(1));
        if index != self.selected {
            self.selected = index;
            self.load_preview();
        }
    }

    pub fn move_by(&mut self, offset: isize) {
        self.select(self.selected.saturating_add_signed(offset));
    }

    pub fn choice(&self) -> Option<PathBuf> {
        if let Some(input) = &self.input {
            let path = input.trim().trim_matches('"');
            return (!path.is_empty()).then(|| self.dir.join(path));
        }
        self.entry(self.selected).map(|e| e.path.clone())
    }

    pub fn type_text(&mut self, text: &str) -> bool {
        if text.chars().any(char::is_control) {
            return false;
        }
        let limit = if self.filter.is_some() {
            256
        } else {
            MAX_INPUT
        };
        let Some(value) = self.input.as_mut().or(self.filter.as_mut()) else {
            return false;
        };
        if value.len() + text.len() > limit {
            return false;
        }
        value.insert_str(self.cursor, text);
        self.cursor += text.len();
        if self.filter.is_some() {
            self.set_filter(self.filter.clone());
        }
        true
    }

    pub fn edit(&mut self, key: KeyCode) {
        use KeyCode::*;
        let Some(value) = self.input.as_mut().or(self.filter.as_mut()) else {
            return;
        };
        let previous = value[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i);
        let next = self.cursor
            + value[self.cursor..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        match key {
            Left => self.cursor = previous,
            Right => self.cursor = next,
            Home => self.cursor = 0,
            End => self.cursor = value.len(),
            Backspace => {
                value.replace_range(previous..self.cursor, "");
                self.cursor = previous;
            }
            Delete => value.replace_range(self.cursor..next, ""),
            Char('u' | 'U') => {
                value.clear();
                self.cursor = 0;
            }
            _ => return,
        }
        if self.filter.is_some() && !matches!(key, Left | Right | Home | End) {
            self.set_filter(self.filter.clone());
        }
    }

    pub fn typing(&self) -> bool {
        self.input.is_some() || self.filter.is_some()
    }
}

fn is_json(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_quoted_paths_with_spaces_and_non_ascii_characters() {
        let mut picker = Picker::new(PathBuf::from("data"), Purpose::Open);
        picker.input = Some(String::new());
        picker.type_text("\"测试 1.JSON\"");
        picker.type_text("\nq");
        assert_eq!(
            picker.choice().unwrap(),
            Path::new("data").join("测试 1.JSON")
        );
        assert!(is_json(&picker.choice().unwrap()));
    }

    #[test]
    fn navigation_is_bounded_even_when_empty() {
        let mut picker = Picker::new(PathBuf::from("."), Purpose::Open);
        picker.move_by(isize::MAX);
        assert!(picker.choice().is_none());
        picker.entries.push(Entry {
            path: "a.json".into(),
            is_dir: false,
        });
        picker.move_by(-1);
        assert_eq!(picker.selected, 0);
    }
}
