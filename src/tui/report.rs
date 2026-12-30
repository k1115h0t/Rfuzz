//! Read just the numeric fields of the CLI's summary, never referenced output files.
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::i18n::{self as m, Lang};

const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Debug, Deserialize, serde::Serialize, Default)]
pub(super) struct Summary {
    pub total: u64,
    pub completed: u64,
    pub requests: u64,
    pub matched: u64,
    pub filtered: u64,
    pub errors: u64,
    pub skipped: u64,
    pub error_counts: Option<ErrorCounts>,
}

#[derive(Clone, Debug, Deserialize, serde::Serialize, Default)]
pub(super) struct ErrorCounts {
    pub timeout: u64,
    pub dns: u64,
    pub connect: u64,
    pub tls: u64,
    pub redirect: u64,
    pub file_descriptor: u64,
    pub request: u64,
    pub other: u64,
}

impl Summary {
    pub fn open(path: PathBuf) -> Result<Self, Issue> {
        Self::all(&path)?
            .into_iter()
            .next()
            .ok_or(Issue::WrongFormat)
    }
    pub fn all(path: &Path) -> Result<Vec<Self>, Issue> {
        let bytes = local_bytes(path)?;
        if is_jsonl(path) {
            parse_lines(&bytes)
        } else {
            decode(&bytes).map(|s| vec![s])
        }
    }
}

pub fn is_jsonl(path: &Path) -> bool {
    path.extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("jsonl"))
}

pub fn local_bytes(path: &Path) -> Result<Vec<u8>, Issue> {
    check_path(path)?;
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() {
        return Err(Issue::NotFile);
    }
    if meta.len() > MAX_BYTES {
        return Err(Issue::TooLarge);
    }
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(Issue::NotFile);
    }
    limited(file)
}
fn parse_lines(bytes: &[u8]) -> Result<Vec<Summary>, Issue> {
    let mut records = vec![];
    for (i, line) in bytes.split(|&b| b == b'\n').enumerate() {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        if records.len() >= 1024 {
            return Err(Issue::TooManyRows);
        }
        records.push(decode(line).map_err(|e| match e {
            Issue::InvalidJson(_, c) => Issue::InvalidJson(i + 1, c),
            Issue::WrongFormat => Issue::WrongRow(i + 1),
            e => e,
        })?);
    }
    if records.is_empty() {
        return Err(Issue::WrongFormat);
    }
    Ok(records)
}
impl Summary {
    pub fn sample(index: usize) -> Self {
        let (total, completed, matched, timeout, connect, dns) = match index % 3 {
            0 => (1000, 1000, 172, 5, 2, 1),
            1 => (1000, 960, 308, 11, 5, 4),
            _ => (1500, 1500, 210, 2, 1, 0),
        };
        let errors = timeout + connect + dns;
        Self {
            total,
            completed,
            requests: completed,
            matched,
            filtered: completed - matched - errors,
            errors,
            skipped: 0,
            error_counts: Some(ErrorCounts {
                timeout,
                connect,
                dns,
                ..Default::default()
            }),
        }
    }
}

pub(super) fn check_path(path: &Path) -> Result<(), Issue> {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if let Some(Component::Prefix(prefix)) = path.components().next() {
            if !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) {
                return Err(Issue::NotFile);
            }
        }
    }
    if path.as_os_str().is_empty() {
        return Err(Issue::NotFile);
    }
    Ok(())
}

fn limited(reader: impl Read) -> Result<Vec<u8>, Issue> {
    // The file may grow between the metadata check and the actual read.
    let mut bytes = Vec::new();
    reader.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Issue::TooLarge);
    }
    Ok(bytes)
}
fn decode(bytes: &[u8]) -> Result<Summary, Issue> {
    let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    serde_json::from_slice(json).map_err(|e| {
        if e.is_data() {
            Issue::WrongFormat
        } else {
            Issue::InvalidJson(e.line(), e.column())
        }
    })
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Issue {
    NotFile,
    TooLarge,
    WrongFormat,
    WrongRow(usize),
    TooManyRows,
    InvalidJson(usize, usize),
    Io(io::ErrorKind),
}

impl From<io::Error> for Issue {
    fn from(error: io::Error) -> Self {
        Self::Io(error.kind())
    }
}

impl Issue {
    pub fn message(&self, lang: Lang) -> String {
        use io::ErrorKind::*;
        let label = match self {
            Self::NotFile => m::NOT_FILE,
            Self::TooLarge => m::TOO_LARGE,
            Self::WrongFormat => m::FORMAT,
            Self::WrongRow(line) => return format!("{} {line}", lang.t(m::ROW_FORMAT)),
            Self::TooManyRows => m::TOO_MANY_ROWS,
            Self::InvalidJson(r, c) => return format!("{} {r} / {c}", lang.t(m::INVALID)),
            Self::Io(NotFound) => m::NOT_FOUND,
            Self::Io(PermissionDenied) => m::DENIED,
            Self::Io(_) => m::CANNOT_READ,
        };
        lang.t(label).to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"{"total":12,"completed":10,"requests":9,"matched":1,"filtered":7,"errors":1,"skipped":1,"output":"ignored","top_signatures":[{}]}"#;

    #[test]
    fn reads_utf8_bom_and_ignores_unrelated_fields() {
        let bytes = format!("\u{feff}{VALID}");
        let summary = decode(bytes.as_bytes()).unwrap();
        assert_eq!(summary.completed, 10);
        assert!(summary.error_counts.is_none());
    }

    #[test]
    fn reads_the_cli_error_breakdown_written_through_the_summary_writer() {
        let counts = crate::engine::progress::ErrorCounts {
            file_descriptor: 1,
            ..Default::default()
        };
        let mut value: serde_json::Value = serde_json::from_str(VALID).unwrap();
        value["error_counts"] = serde_json::to_value(counts).unwrap();
        let mut json = Vec::new();
        crate::output::write_summary_json(&mut json, &value).unwrap();
        let parsed = decode(&json).unwrap();
        assert_eq!(parsed.error_counts.unwrap().file_descriptor, 1);
    }

    #[cfg(windows)]
    #[test]
    fn rejects_unc_and_device_paths_before_accessing_the_filesystem() {
        for path in [
            r"\\server\share\file.json",
            r"\\.\pipe\name",
            r"\\?\UNC\server\share\file",
        ] {
            assert_eq!(check_path(Path::new(path)), Err(Issue::NotFile));
        }
    }

    #[test]
    fn distinguishes_malformed_json_from_incompatible_reports() {
        assert!(matches!(decode(&b"{"[..]), Err(Issue::InvalidJson(..))));
        for bad in [
            "{}".to_string(),
            VALID.replace("12", "-1"),
            VALID.replace("12", "1.5"),
        ] {
            assert_eq!(decode(bad.as_bytes()).unwrap_err(), Issue::WrongFormat);
        }
    }

    #[test]
    fn reading_stops_at_the_limit_even_for_unbounded_input() {
        assert_eq!(limited(io::repeat(b' ')).unwrap_err(), Issue::TooLarge);
    }
}
