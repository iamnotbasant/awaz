#![allow(dead_code)]
//! Updater transport (disabled in Awaz 1.0.0: no network calls are made).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use color_eyre::eyre::{Result, bail};

use super::protocol::Target;

pub const MAX_MANIFEST_BYTES: u64 = 256 * 1024;

/// What every request names itself: the app, channel, and version.
pub fn user_agent(channel: &str, version: &str) -> String {
    format!("awaz/{channel}/{version}")
}

/// The last manifest cached (unused when updater is disabled).
#[derive(Default)]
pub struct ManifestCache {
    url: Option<String>,
    etag: Option<String>,
    body: Option<String>,
}

impl ManifestCache {
    /// Disabled in Awaz 1.0.0: never performs network requests.
    pub fn fetch(
        &mut self,
        _url: &str,
        _user_agent: &str,
        _scratch: &Path,
        _max_time: Duration,
    ) -> Result<String> {
        bail!("updates are disabled in Awaz")
    }
}

fn valid_etag(etag: &str) -> bool {
    !etag.is_empty() && !etag.chars().any(char::is_control)
}

/// Disabled in Awaz 1.0.0: never downloads updates.
pub fn download(
    _url: &str,
    _user_agent: &str,
    _target: &Target,
    _directory: &Path,
    _canceled: Option<&AtomicBool>,
) -> Result<PathBuf> {
    bail!("updates are disabled in Awaz")
}

fn valid_file_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 200
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._+-".contains(byte))
}

pub fn verify(path: &Path, target: &Target) -> Result<()> {
    let size = fs::metadata(path)?.len();
    if size != target.size {
        bail!("the update has {size} bytes, expected {}", target.size);
    }
    if crate::transcription::models::sha256_hex(path, None)? != target.sha256 {
        bail!("the update's SHA-256 does not match the manifest");
    }
    Ok(())
}

/// Removes downloads other than `keep` (a target's SHA-256).
pub fn prune(directory: &Path, keep: Option<&str>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if keep != name.to_str()
            && name.len() == 64
            && entry.path().is_dir()
            && let Err(error) = fs::remove_dir_all(entry.path())
        {
            tracing::warn!(%error, path = %entry.path().display(), "could not remove an old update download");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_name_the_app_channel_and_version() {
        assert_eq!(user_agent("dev", "0.0.0-dev-171"), "awaz/dev/0.0.0-dev-171");
        assert_eq!(user_agent("stable", "1.0.0"), "awaz/stable/1.0.0");
    }

    #[test]
    fn etags_with_control_characters_are_dropped() {
        assert!(valid_etag("\"new\""));
        assert!(!valid_etag(""));
        assert!(!valid_etag("\"a\nb\""));
    }

    #[test]
    fn downloads_are_checked_against_size_and_sha256() {
        let directory =
            std::env::temp_dir().join(format!("awaz-update-verify-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("file");
        fs::write(&path, b"new").unwrap();
        let mut target = Target {
            url: "files/x/file".into(),
            size: 3,
            sha256: crate::transcription::models::sha256_hex(&path, None).unwrap(),
        };
        assert!(verify(&path, &target).is_ok());
        target.size = 4;
        assert!(verify(&path, &target).is_err());
        target.size = 3;
        target.sha256 = "a".repeat(64);
        assert!(verify(&path, &target).is_err());
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn network_fetch_and_download_are_disabled() {
        let directory =
            std::env::temp_dir().join(format!("awaz-update-disabled-{}", std::process::id()));
        let target = Target {
            url: "files/abc/Awaz.zip".into(),
            size: 5,
            sha256: "a".repeat(64),
        };
        assert!(
            ManifestCache::default()
                .fetch(
                    "https://invalid.invalid/stable.json",
                    "awaz/stable/1.0.0",
                    &directory,
                    Duration::from_secs(1),
                )
                .is_err()
        );
        assert!(
            download(
                "https://invalid.invalid/Awaz.zip",
                "awaz/stable/1.0.0",
                &target,
                &directory,
                None,
            )
            .is_err()
        );
        assert!(
            !valid_file_name("../x")
                && !valid_file_name(".hidden")
                && valid_file_name("Awaz-1.0.0-windows-x64.exe")
        );
    }
}
