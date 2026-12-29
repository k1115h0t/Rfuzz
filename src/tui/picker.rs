use std::fs;
use std::path::{Path, PathBuf};

use super::report::{check_path, Issue};

const MAX_ENTRIES: usize = 4096;
const MAX_INPUT: usize = 4096;

pub(super) struct Picker {
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    pub selected: usize,
    pub truncated: bool,
    pub input: Option<String>,
    pub baseline: bool,
}

pub(super) struct Entry {
    pub path: PathBuf,
    pub is_dir: bool,
}

impl Picker {
    pub fn new(dir: PathBuf, baseline: bool) -> Self {
        Self {
            dir,
            entries: vec![],
            selected: 0,
            truncated: false,
            input: None,
            baseline,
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
            self.entries.get(self.selected).map(|e| e.path.as_path())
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
        self.dir = dir.to_owned();
        self.entries = entries;
        self.truncated = truncated;
        self.input = None;
        Ok(())
    }

    pub fn move_by(&mut self, offset: isize) {
        self.selected = self
            .selected
            .saturating_add_signed(offset)
            .min(self.entries.len().saturating_sub(1));
    }

    pub fn choice(&self) -> Option<PathBuf> {
        if let Some(input) = &self.input {
            let path = input.trim().trim_matches('"');
            return (!path.is_empty()).then(|| self.dir.join(path));
        }
        self.entries.get(self.selected).map(|e| e.path.clone())
    }

    pub fn type_text(&mut self, text: &str) {
        if let Some(input) = self.input.as_mut() {
            if input.len() + text.len() <= MAX_INPUT && !text.chars().any(char::is_control) {
                input.push_str(text);
            }
        }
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
        let mut picker = Picker::new(PathBuf::from("data"), false);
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
        let mut picker = Picker::new(PathBuf::from("."), false);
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
