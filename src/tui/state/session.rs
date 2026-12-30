//! Explicit, non-executable workspace bookmarks. Restoring never opens a referenced file.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::super::{
    i18n::{self as m, Label},
    picker::MAX_INPUT,
    report::{check_path, local_bytes},
};
use super::{
    app::App,
    dialog::Dialog,
    export::{Save, SaveData},
    task::Source,
};

const VERSION: u8 = 1;
const MAX_ITEMS: usize = 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Session {
    version: u8,
    tasks: Vec<Bookmark>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Bookmark {
    #[serde(default)]
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sample: Option<usize>,
    #[serde(default)]
    record: usize,
}
pub fn session_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rfuzz-session"))
}
fn valid_name(name: &str) -> bool {
    name.chars().count() <= 96 && !name.chars().any(char::is_control)
}

impl Bookmark {
    fn source(&self, parent: &Path) -> Result<Source, Label> {
        if !valid_name(&self.name) {
            return Err(m::BAD_SESSION);
        }
        match (&self.file, self.sample) {
            (Some(p), None) if self.record < MAX_ITEMS => {
                let raw = p.to_str().ok_or(m::BAD_SESSION)?;
                if raw.len() > MAX_INPUT
                    || raw.chars().any(char::is_control)
                    || p.file_name().is_none()
                {
                    return Err(m::BAD_SESSION);
                }
                check_path(p).map_err(|_| m::NOT_FILE)?;
                let path = parent.join(p);
                check_path(&path).map_err(|_| m::NOT_FILE)?;
                Ok(Source::File(path))
            }
            (None, Some(i @ 0..=2)) if self.record == 0 => Ok(Source::Sample(i)),
            (None, None) if self.record == 0 => Ok(Source::Blank),
            _ => Err(m::BAD_SESSION),
        }
    }
}
impl App {
    fn session_bytes(&self) -> Result<Vec<u8>, Label> {
        if self.manager.tasks.is_empty() || self.manager.tasks.len() > MAX_ITEMS {
            return Err(m::SESSION_COUNT);
        }
        let mut entries = Vec::with_capacity(self.manager.tasks.len());
        for t in &self.manager.tasks {
            let (file, sample) = match &t.source {
                Source::Blank | Source::Live => (None, None),
                Source::File(path) | Source::Jsonl(path) => (Some(path.clone()), None),
                Source::Sample(i) => (None, Some(*i)),
            };
            let entry = Bookmark {
                name: t.name.clone(),
                file,
                sample,
                record: t.record,
            };
            entry.source(&self.dir)?;
            entries.push(entry)
        }
        let mut data = serde_json::to_vec_pretty(&Session {
            version: VERSION,
            tasks: entries,
        })
        .map_err(|_| m::BAD_SESSION)?;
        data.push(b'\n');
        if data.len() > 1024 * 1024 {
            return Err(m::TOO_LARGE);
        }
        Ok(data)
    }
    pub fn save_session(&mut self) {
        match self.session_bytes() {
            Ok(bytes) => {
                self.dialog = Some(Dialog::Save(Save::new(
                    self.dir.clone(),
                    SaveData::Session(bytes),
                )))
            }
            Err(label) => self.fail(label),
        }
    }
    pub fn restore_session(&mut self, path: &Path) -> bool {
        if !session_path(path) {
            self.fail(m::SESSION_EXT);
            return false;
        }
        let raw = match local_bytes(path) {
            Ok(raw) => raw,
            Err(e) => {
                self.notify(e.message(self.lang), true);
                return false;
            }
        };
        let Ok(session) =
            serde_json::from_slice::<Session>(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw))
        else {
            self.fail(m::BAD_SESSION);
            return false;
        };
        if session.version != VERSION {
            self.fail(m::BAD_SESSION);
            return false;
        }
        if session.tasks.is_empty() || session.tasks.len() > MAX_ITEMS {
            self.fail(m::SESSION_COUNT);
            return false;
        }
        let parent = path.parent().unwrap_or(&self.dir).to_path_buf();
        let mut validated = Vec::with_capacity(session.tasks.len());
        for item in session.tasks {
            let source = match item.source(&parent) {
                Ok(s) => s,
                Err(e) => {
                    self.fail(e);
                    return false;
                }
            };
            validated.push((item, source));
        }
        if self.manager.tasks.len() == 1 && self.manager.empty_slot() {
            self.manager.tasks.clear();
            self.manager.active = None;
        }
        let first = self.manager.tasks.len();
        for (item, source) in validated {
            let mut t = self.manager.fresh();
            t.name = item.name;
            t.record = item.record;
            t.source = source;
            t.log(m::FROM_SESSION, false);
            self.manager.tasks.push(t);
        }
        self.dir = parent;
        self.picker = None;
        self.pending_baseline = None;
        self.manager.marks.clear();
        self.manager.row = first;
        if self.manager.tasks.len() == first + 1 {
            self.jump(first + 1)
        } else {
            self.jump(0)
        }
        self.info(m::SESSION_OPENED);
        true
    }
}
