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

use crate::output::{OutputRecord, ResultWriter};

pub enum SaveData {
    Totals(Vec<Summary>),
    Hits {
        records: Vec<OutputRecord>,
        command: String,
    },
    ErrorWords(Vec<String>),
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
        let default = match &data {
            SaveData::Session(_) => "rfuzz.rfuzz-session",
            SaveData::Hits { .. } => "rfuzz-results.jsonl",
            SaveData::ErrorWords(_) => "rfuzz-failed-inputs.txt",
            SaveData::Totals(_) => "rfuzz-totals.jsonl",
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
        let ext = match (&self.data, extension(&path).as_str()) {
            (SaveData::ErrorWords(_), _) => "txt",
            (SaveData::Hits { .. }, "jsonl") => "csv",
            (SaveData::Hits { .. }, "csv") => "txt",
            (SaveData::Hits { .. }, "txt") => "md",
            (SaveData::Hits { .. }, _) => "jsonl",
            (_, "jsonl") => "csv",
            (_, "csv") => "md",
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
            SaveData::Hits { records, command } => {
                encode_hits(records, command, &extension(&self.path()), lang)
            }
            SaveData::ErrorWords(words) => Ok(words.join("\n").into_bytes()),
        }
    }
}

struct SharedVecWriter(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
impl Write for SharedVecWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn encode_hits(
    records: &[OutputRecord],
    command: &str,
    format: &str,
    lang: Lang,
) -> Result<Vec<u8>, Label> {
    let shared = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
    match format {
        "jsonl" => {
            let mut w =
                crate::output::jsonl::JsonlWriter::new(Box::new(SharedVecWriter(shared.clone())));
            for rec in records {
                w.write_record(rec, None).map_err(|_| m::BAD_WRITE)?;
            }
            w.flush().map_err(|_| m::BAD_WRITE)?;
            let out = shared.lock().unwrap().clone();
            Ok(out)
        }
        "csv" => {
            let mut w = crate::output::csv::CsvResultWriter::new(Box::new(SharedVecWriter(
                shared.clone(),
            )));
            for rec in records {
                w.write_record(rec, None).map_err(|_| m::BAD_WRITE)?;
            }
            w.flush().map_err(|_| m::BAD_WRITE)?;
            let out = shared.lock().unwrap().clone();
            Ok(out)
        }
        "txt" => {
            let mut out = String::new();
            for rec in records {
                out.push_str(&rec.url);
                out.push('\n');
            }
            Ok(out.into_bytes())
        }
        "md" => {
            let mut report = format!("# rfuzz · {}\n\n", lang.t(m::RESULTS));
            if !command.is_empty() {
                report.push_str(&format!("```bash\n{command}\n```\n\n"));
            }
            report.push_str("| Status | Size | Words | Lines | Time(ms) | Input | URL |\n");
            report.push_str("| ---: | ---: | ---: | ---: | ---: | --- | --- |\n");
            for rec in records {
                report.push_str(&format!(
                    "| {} | {} | {} | {} | {} | {} | {} |\n",
                    rec.status, rec.size, rec.words, rec.lines, rec.time_ms, rec.input, rec.url
                ));
            }
            Ok(report.into_bytes())
        }
        _ => Err(m::WRONG_EXT),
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
        if let Some(task) = self.manager.task() {
            if let Some(live) = &task.live {
                if task.tab == super::task::Tab::Errors {
                    let cat = task.cursor().min(7);
                    let words: Vec<String> = live.error_samples[cat]
                        .iter()
                        .map(|s| s.input.clone())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if words.is_empty() {
                        self.fail(m::NO_EXPORT);
                        return;
                    }
                    self.dialog = Some(Dialog::Save(Save::new(
                        self.dir.clone(),
                        SaveData::ErrorWords(words),
                    )));
                    return;
                }
                let marked_any = live.hits.iter().any(|h| h.marked);
                let records: Vec<OutputRecord> = live
                    .visible_indices()
                    .into_iter()
                    .map(|i| &live.hits[i])
                    .filter(|h| !marked_any || h.marked)
                    .map(|h| h.record.clone())
                    .collect();
                let command = task.form.command_line();
                self.dialog = Some(Dialog::Save(Save::new(
                    self.dir.clone(),
                    SaveData::Hits { records, command },
                )));
                return;
            }
        }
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
