//! Read just the numeric fields of the CLI's summary, never referenced output files.
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::Lang;

const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Deserialize)]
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

#[derive(Debug, Deserialize)]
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

pub(super) enum Source {
    File(PathBuf),
    ExampleA,
    ExampleB,
}

pub(super) struct Report {
    pub source: Source,
    pub summary: Summary,
}

impl Report {
    pub fn path(&self) -> Option<&Path> {
        match &self.source {
            Source::File(path) => Some(path),
            _ => None,
        }
    }

    pub fn open(path: PathBuf) -> Result<Self, Issue> {
        check_path(&path)?;
        let meta = fs::symlink_metadata(&path)?;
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
        let file = options.open(&path)?;
        if !file.metadata()?.is_file() {
            return Err(Issue::NotFile);
        }
        Ok(Self {
            source: Source::File(path),
            summary: decode(file)?,
        })
    }

    pub fn demo(baseline: bool) -> Self {
        let (completed, matched, filtered, timeout, connect, dns) = if baseline {
            (960, 308, 632, 11, 5, 4)
        } else {
            (1000, 172, 820, 5, 2, 1)
        };
        Self {
            source: if baseline {
                Source::ExampleB
            } else {
                Source::ExampleA
            },
            summary: Summary {
                total: 1000,
                completed,
                requests: completed,
                matched,
                filtered,
                errors: timeout + connect + dns,
                skipped: 0,
                error_counts: Some(ErrorCounts {
                    timeout,
                    connect,
                    dns,
                    tls: 0,
                    redirect: 0,
                    file_descriptor: 0,
                    request: 0,
                    other: 0,
                }),
            },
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

fn decode(reader: impl Read) -> Result<Summary, Issue> {
    // The file may grow between the metadata check and the actual read.
    let mut bytes = Vec::new();
    reader.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Issue::TooLarge);
    }
    let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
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
        match self {
            Self::NotFile => lang.t("请选择本地普通文件", "Choose a regular local file"),
            Self::TooLarge => lang.t(
                "文件超过 1 MiB，请选择摘要",
                "File exceeds 1 MiB. Choose a summary",
            ),
            Self::WrongFormat => lang.t(
                "格式不符，请选择 Rfuzz 摘要 JSON",
                "Expected an Rfuzz summary JSON file",
            ),
            Self::InvalidJson(line, column) => {
                return match lang {
                    Lang::Zh => format!("JSON 无效，第 {line} 行第 {column} 列"),
                    Lang::En => format!("Invalid JSON at line {line}, column {column}"),
                }
            }
            Self::Io(NotFound) => lang.t("未找到文件或目录", "File or folder not found"),
            Self::Io(PermissionDenied) => lang.t("没有读取权限", "Permission denied"),
            Self::Io(_) => lang.t("读取失败，请检查路径", "Cannot read this path"),
        }
        .to_owned()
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
        let parsed = decode(&json[..]).unwrap();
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
        assert_eq!(decode(io::repeat(b' ')).unwrap_err(), Issue::TooLarge);
    }
}
