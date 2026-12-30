//! Explicitly requested aggregate exports. Input paths and unrelated JSON fields never leave the viewer.
use super::super::{
    i18n::{self as m, Label, Lang},
    report::{check_path, Summary},
};
use super::{
    app::App,
    dialog::{Dialog, Editor},
    task::FIELDS,
};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

const HEADERS: [&str; 15] = [
    "total",
    "completed",
    "requests",
    "matched",
    "filtered",
    "errors",
    "skipped",
    "timeout",
    "dns",
    "connect",
    "tls",
    "redirect",
    "file_descriptor",
    "request",
    "other",
];

pub enum SaveData {
    Totals(Vec<Summary>),
    Session(Vec<u8>),
}
pub struct Save {
    pub input: Editor,
    pub data: SaveData,
    pub overwrite: bool,
    pub choice: usize,
    pub dir: PathBuf,
}

impl Save {
    pub fn new(dir: PathBuf, data: SaveData) -> Self {
        let default = if matches!(data, SaveData::Session(_)) {
            "rfuzz.rfuzz-session"
        } else {
            "rfuzz-totals.jsonl"
        };
        Self {
            dir,
            data,
            input: Editor::new(default.into()),
            overwrite: false,
            choice: 0,
        }
    }
    pub fn is_session(&self) -> bool {
        matches!(self.data, SaveData::Session(_))
    }
    pub fn path(&self) -> PathBuf {
        self.dir.join(self.input.value.trim().trim_matches('"'))
    }
    pub fn next_format(&mut self) {
        if self.is_session() {
            return;
        }
        let mut path = PathBuf::from(self.input.value.trim().trim_matches('"'));
        let ext = match extension(&path).as_str() {
            "jsonl" => "csv",
            "csv" => "md",
            _ => "jsonl",
        };
        path.set_extension(ext);
        self.input = Editor::new(path.to_string_lossy().into_owned())
    }
    pub fn bytes(&self, lang: Lang) -> Result<Vec<u8>, Label> {
        match &self.data {
            SaveData::Session(bytes) if super::session::session_path(&self.path()) => {
                Ok(bytes.clone())
            }
            SaveData::Session(_) => Err(m::SESSION_EXT),
            SaveData::Totals(rows) => encode(rows, &extension(&self.path()), lang),
        }
    }
}
fn extension(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

fn encode(rows: &[Summary], format: &str, lang: Lang) -> Result<Vec<u8>, Label> {
    let mut buffer = Vec::new();
    match format {
        "jsonl" => {
            for s in rows {
                serde_json::to_writer(&mut buffer, s).map_err(|_| m::BAD_WRITE)?;
                buffer.push(b'\n');
            }
        }
        "csv" => {
            buffer.extend(HEADERS.join(",").bytes());
            buffer.push(b'\n');
            for s in rows {
                let values = (0..HEADERS.len())
                    .map(|i| s.number(i).map(|v| v.to_string()).unwrap_or_default())
                    .collect::<Vec<_>>();
                buffer.extend(values.join(",").bytes());
                buffer.push(b'\n')
            }
        }
        "md" => {
            let mut report = format!("# rfuzz · {}\n\n", lang.t(m::RESULTS));
            for (n, s) in rows.iter().enumerate() {
                report.push_str(&format!(
                    "## {} {}\n\n| {} | {} |\n| --- | ---: |\n",
                    lang.t(m::TASK),
                    n + 1,
                    lang.t(m::METRIC),
                    lang.t(m::COUNT)
                ));
                for (i, &label) in FIELDS.iter().enumerate() {
                    if let Some(v) = s.number(i) {
                        report.push_str(&format!("| {} | {v} |\n", lang.t(label)))
                    }
                }
                report.push('\n')
            }
            buffer = report.into_bytes()
        }
        _ => return Err(m::WRONG_EXT),
    }
    if format == "jsonl" && (rows.len() > 1024 || buffer.len() > 1024 * 1024) {
        return Err(m::TOO_LARGE);
    }
    Ok(buffer)
}

// Write a sibling first. A failed write must leave the existing destination intact.
fn store(path: &Path, bytes: &[u8], replace: bool) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut attempt = 0;
    let (tmp, mut file) = loop {
        let name = dir.join(format!(".rfuzz-view-{}-{attempt}.part", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&name) {
            Ok(f) => break (name, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && attempt < 100 => attempt += 1,
            Err(e) => return Err(e),
        }
    };
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| {
        if replace {
            fs::rename(&tmp, path)
        } else {
            fs::hard_link(&tmp, path)
        }
    });
    if !replace || result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}
impl App {
    pub fn start_export(&mut self) {
        let mut rows = vec![];
        for id in self.manager.selection() {
            let Some(s) = self
                .manager
                .index(id)
                .and_then(|i| self.manager.tasks[i].data.clone())
            else {
                self.fail(m::NO_EXPORT);
                return;
            };
            rows.push(s)
        }
        if rows.is_empty() {
            self.fail(m::NO_EXPORT);
            return;
        }
        self.dialog = Some(Dialog::Save(Save::new(
            self.dir.clone(),
            SaveData::Totals(rows),
        )));
    }
    pub fn write_save(&mut self) {
        let Some(Dialog::Save(save)) = &mut self.dialog else {
            return;
        };
        let path = save.path();
        if check_path(&path).is_err() || path.file_name().is_none() {
            self.fail(m::NOT_FILE);
            return;
        }
        let bytes = match save.bytes(self.lang) {
            Ok(b) => b,
            Err(msg) => {
                self.fail(msg);
                return;
            }
        };
        match fs::symlink_metadata(&path) {
            Ok(meta) if !meta.is_file() => {
                self.fail(m::NOT_FILE);
                return;
            }
            Ok(_) => {
                let Ok(dest) = path.canonicalize() else {
                    self.fail(m::BAD_WRITE);
                    return;
                };
                let protected = self.manager.tasks.iter().any(|task| match &task.source {
                    super::task::Source::File(p) => {
                        p == &path || p.canonicalize().is_ok_and(|v| v == dest)
                    }
                    _ => false,
                });
                if protected {
                    self.fail(m::PROTECTED);
                    return;
                }
                if !save.overwrite {
                    save.overwrite = true;
                    save.choice = 0;
                    return;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => save.overwrite = false,
            Err(_) => {
                self.fail(m::BAD_WRITE);
                return;
            }
        }
        if store(&path, &bytes, save.overwrite).is_err() {
            save.overwrite = false;
            self.fail(m::BAD_WRITE);
            return;
        }
        if save.is_session() {
            for task in &mut self.manager.tasks {
                task.dirty = false;
            }
        }
        self.dialog = None;
        self.notify(format!("{}  {}", self.t(m::SAVED), path.display()), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_error_counts_are_not_exported_as_zero() {
        let s = Summary {
            total: 1,
            ..Default::default()
        };
        let csv = String::from_utf8(encode(&[s], "csv", Lang::En).unwrap()).unwrap();
        assert!(csv.lines().nth(1).unwrap().ends_with(",,,,,,,,"));
    }
    #[test]
    fn text_exports_have_fixed_columns_and_translated_headings() {
        let s = Summary::sample(0);
        let csv =
            String::from_utf8(encode(std::slice::from_ref(&s), "csv", Lang::En).unwrap()).unwrap();
        assert!(csv.lines().all(|line| line.split(',').count() == 15));
        let md = String::from_utf8(encode(&[s], "md", Lang::Zh).unwrap()).unwrap();
        assert!(md.contains("| 错误 | 8 |"));
    }
}
