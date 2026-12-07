//! Crash report persistence and prefilled GitHub issue URL builder.
//!
//! Never stores or embeds any GitHub token: clicking Report opens the user's
//! browser to `github.com/iamnotbasant/awaz/issues/new` with the category
//! label, title, and crash/environment summary prefilled.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const GITHUB_NEW_ISSUE_URL: &str = "https://github.com/iamnotbasant/awaz/issues/new";
const LATEST_REPORT_FILE: &str = "crash-latest.json";
const MAX_BACKTRACE_CHARS: usize = 1_800;
const MAX_ERROR_CHARS: usize = 500;

/// Issue category mapped to GitHub issue labels.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum ReportCategory {
    #[default]
    Crash,
    Dictation,
    Cleanup,
    Ui,
    Other,
}

impl ReportCategory {
    pub(crate) const ALL: [Self; 5] = [
        Self::Crash,
        Self::Dictation,
        Self::Cleanup,
        Self::Ui,
        Self::Other,
    ];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Crash => "Crash",
            Self::Dictation => "Dictation",
            Self::Cleanup => "Cleanup",
            Self::Ui => "UI",
            Self::Other => "Other",
        }
    }

    pub(crate) const fn github_label(self) -> &'static str {
        match self {
            Self::Crash => "crash",
            Self::Dictation => "dictation",
            Self::Cleanup => "cleanup",
            Self::Ui => "ui",
            Self::Other => "other",
        }
    }

    pub(crate) const fn index(self) -> usize {
        self as usize
    }

    pub(crate) const fn from_index(index: usize) -> Self {
        match index {
            0 => Self::Crash,
            1 => Self::Dictation,
            2 => Self::Cleanup,
            3 => Self::Ui,
            _ => Self::Other,
        }
    }
}

/// A local panic crash report written by the panic hook and read on the next launch.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct CrashReport {
    pub(crate) version: String,
    pub(crate) os: String,
    pub(crate) arch: String,
    pub(crate) timestamp_ms: u64,
    pub(crate) thread: String,
    pub(crate) error: String,
    pub(crate) backtrace: String,
    #[serde(default)]
    pub(crate) acknowledged: bool,
}

fn truncate_chars(text: &str, max: usize) -> String {
    let mut out = String::new();
    for (count, ch) in text.chars().enumerate() {
        if count >= max {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

/// Directory storing local crash reports inside `logs_dir`.
fn report_path_in(dir: &Path) -> PathBuf {
    dir.join(LATEST_REPORT_FILE)
}

pub(crate) fn latest_report_path() -> Option<PathBuf> {
    crate::app_paths::logs_dir()
        .ok()
        .map(|dir| report_path_in(&dir))
}

/// Writes a crash report synchronously from the panic hook without panicking.
pub(crate) fn record_panic(error: &str, backtrace: &str) {
    let Ok(dir) = crate::app_paths::logs_dir() else {
        return;
    };
    let _ = record_panic_to(&dir, error, backtrace, crate::history::now_ms());
}

pub(crate) fn record_panic_to(
    dir: &Path,
    error: &str,
    backtrace: &str,
    timestamp_ms: u64,
) -> std::io::Result<PathBuf> {
    let _ = fs::create_dir_all(dir);
    let report = CrashReport {
        version: crate::VERSION.to_owned(),
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        timestamp_ms,
        thread: std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_owned(),
        error: truncate_chars(error.trim(), MAX_ERROR_CHARS),
        backtrace: truncate_chars(backtrace.trim(), MAX_BACKTRACE_CHARS),
        acknowledged: false,
    };
    let json = serde_json::to_vec_pretty(&report).map_err(std::io::Error::other)?;
    let latest = report_path_in(dir);
    fs::write(&latest, &json)?;
    let archive = dir.join(format!("crash-{timestamp_ms}.json"));
    let _ = fs::write(archive, &json);
    Ok(latest)
}

/// Reads the unacknowledged crash report from the previous run, if any.
pub(crate) fn load_unacknowledged() -> Option<CrashReport> {
    let path = latest_report_path()?;
    load_unacknowledged_from(&path)
}

pub(crate) fn load_unacknowledged_from(path: &Path) -> Option<CrashReport> {
    let bytes = fs::read(path).ok()?;
    let report: CrashReport = serde_json::from_slice(&bytes).ok()?;
    (!report.acknowledged).then_some(report)
}

/// Marks the latest crash report as acknowledged so the banner does not repeat.
pub(crate) fn acknowledge() {
    if let Some(path) = latest_report_path() {
        acknowledge_at(&path);
    }
}

pub(crate) fn acknowledge_at(path: &Path) {
    let Ok(bytes) = fs::read(path) else {
        return;
    };
    let Ok(mut report) = serde_json::from_slice::<CrashReport>(&bytes) else {
        let _ = fs::remove_file(path);
        return;
    };
    report.acknowledged = true;
    if let Ok(json) = serde_json::to_vec_pretty(&report) {
        let _ = fs::write(path, json);
    }
}

/// Builds a prefilled GitHub new-issue URL for `category`, never using any token.
pub(crate) fn github_issue_url(
    category: ReportCategory,
    note: &str,
    crash: Option<&CrashReport>,
) -> String {
    let summary = note.trim();
    let title = if !summary.is_empty() {
        format!("[{}] {}", category.label(), truncate_chars(summary, 80))
    } else if let Some(crash) = crash
        && category == ReportCategory::Crash
    {
        format!(
            "[Crash] {}",
            truncate_chars(crash.error.lines().next().unwrap_or("Unexpected crash"), 72)
        )
    } else {
        format!("[{}] Awaz {} report", category.label(), crate::VERSION)
    };

    let mut body = String::new();
    body.push_str(&format!("**Category:** {}\n", category.label()));
    body.push_str(&format!("**Awaz version:** {}\n", crate::VERSION));
    body.push_str(&format!(
        "**OS:** {} ({})\n",
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    if !summary.is_empty() {
        body.push_str("\n### Description\n");
        body.push_str(&truncate_chars(summary, 800));
        body.push('\n');
    }
    if let Some(crash) = crash {
        body.push_str("\n### Crash details\n");
        body.push_str(&format!(
            "- **Version:** {}\n- **Platform:** {} ({})\n- **Thread:** {}\n- **Timestamp (ms):** {}\n",
            crash.version, crash.os, crash.arch, crash.thread, crash.timestamp_ms
        ));
        body.push_str(&format!(
            "\n```\n{}\n```\n",
            truncate_chars(&crash.error, 400)
        ));
        if !crash.backtrace.is_empty() {
            body.push_str(&format!(
                "\n<details>\n<summary>Stack trace</summary>\n\n```\n{}\n```\n</details>\n",
                truncate_chars(&crash.backtrace, 1_400)
            ));
        }
    }

    url::Url::parse_with_params(
        GITHUB_NEW_ISSUE_URL,
        &[
            ("labels", category.github_label()),
            ("title", title.as_str()),
            ("body", body.as_str()),
        ],
    )
    .map(|url| url.to_string())
    .unwrap_or_else(|_| GITHUB_NEW_ISSUE_URL.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panic_report_round_trips_and_acknowledges() {
        let dir = std::env::temp_dir().join(format!(
            "awaz-crash-test-{}-{}",
            std::process::id(),
            crate::history::now_ms()
        ));
        let path = record_panic_to(&dir, "panicked at foo:12", "0: bar\n1: baz", 1_700_000_000)
            .expect("write crash report");
        let loaded = load_unacknowledged_from(&path).expect("unacknowledged report");
        assert_eq!(loaded.error, "panicked at foo:12");
        assert_eq!(loaded.backtrace, "0: bar\n1: baz");
        assert!(!loaded.acknowledged);

        acknowledge_at(&path);
        assert!(load_unacknowledged_from(&path).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn github_issue_url_prefills_category_label_and_crash_without_tokens() {
        let report = CrashReport {
            version: "1.2.7".into(),
            os: "windows".into(),
            arch: "x86_64".into(),
            timestamp_ms: 1_700_000_000,
            thread: "main".into(),
            error: "index out of bounds".into(),
            backtrace: "frame 0\nframe 1".into(),
            acknowledged: false,
        };
        let url = github_issue_url(ReportCategory::Crash, "", Some(&report));
        assert!(url.starts_with("https://github.com/iamnotbasant/awaz/issues/new?"));
        let parsed = url::Url::parse(&url).unwrap();
        let params: std::collections::HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(params.get("labels").map(String::as_str), Some("crash"));
        assert!(params["title"].contains("[Crash]"));
        assert!(params["body"].contains("index out of bounds"));
        assert!(params["body"].contains("frame 0"));
        assert!(!url.contains("ghp_") && !url.contains("gho_") && !url.contains("Bearer"));

        let ui_url = github_issue_url(ReportCategory::Ui, "Button misaligned", None);
        let parsed_ui = url::Url::parse(&ui_url).unwrap();
        let ui_params: std::collections::HashMap<_, _> =
            parsed_ui.query_pairs().into_owned().collect();
        assert_eq!(ui_params.get("labels").map(String::as_str), Some("ui"));
        assert!(ui_params["title"].contains("[UI] Button misaligned"));
    }
}
