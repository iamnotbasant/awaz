//! GitHub Releases asset selection, streaming download, integrity verification,
//! and detached installer launch for Awaz's in-app updater.

use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use color_eyre::eyre::{Result, WrapErr, bail, eyre};

pub(super) const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/iamnotbasant/awaz/releases/latest";
pub(super) const GITHUB_RELEASES_PAGE: &str = "https://github.com/iamnotbasant/awaz/releases";
pub(super) const GITHUB_DOWNLOAD_PREFIX: &str =
    "https://github.com/iamnotbasant/awaz/releases/download/";

const RELEASE_CHECK_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const DOWNLOAD_BUFFER_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, serde::Deserialize)]
pub(super) struct GitHubAsset {
    pub(super) name: String,
    pub(super) browser_download_url: String,
    pub(super) size: u64,
    #[serde(default)]
    pub(super) digest: Option<String>,
}

#[derive(serde::Deserialize)]
pub(super) struct GitHubRelease {
    pub(super) tag_name: String,
    pub(super) html_url: String,
    #[serde(default)]
    pub(super) body: Option<String>,
    #[serde(default)]
    pub(super) assets: Vec<GitHubAsset>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct ReleaseAsset {
    pub(super) name: String,
    pub(super) url: String,
    pub(super) size: u64,
    pub(super) sha256: Option<String>,
}

/// Maps Rust `std::env::consts::ARCH` values to Windows installer suffixes.
pub(super) fn installer_arch(arch: &str) -> Option<&'static str> {
    match arch {
        "x86_64" => Some("x64"),
        "aarch64" => Some("arm64"),
        _ => None,
    }
}

/// Parses a GitHub asset digest (`"sha256:<64 hex chars>"`) into lowercase hex.
pub(super) fn parse_sha256_digest(digest: Option<&str>) -> Option<String> {
    let raw = digest?.trim();
    let hex = raw
        .strip_prefix("sha256:")
        .or_else(|| raw.strip_prefix("SHA256:"))?;
    let lower = hex.to_ascii_lowercase();
    (lower.len() == 64 && lower.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(lower)
}

/// Selects the exact Windows installer asset matching `version` and `arch`.
pub(super) fn pick_installer_asset(
    assets: &[GitHubAsset],
    version: &str,
    arch: &str,
) -> Option<ReleaseAsset> {
    let arch = installer_arch(arch)?;
    let clean_version = version.trim().trim_start_matches(['v', 'V']);
    if clean_version.is_empty() {
        return None;
    }
    let expected_name = format!("AwazSetup-{clean_version}-windows-{arch}.exe");
    assets.iter().find_map(|asset| {
        if asset.name != expected_name
            || !asset
                .browser_download_url
                .starts_with(GITHUB_DOWNLOAD_PREFIX)
            || asset.size == 0
        {
            return None;
        }
        Some(ReleaseAsset {
            name: asset.name.clone(),
            url: asset.browser_download_url.clone(),
            size: asset.size,
            sha256: parse_sha256_digest(asset.digest.as_deref()),
        })
    })
}

pub(super) fn fetch_github_release(user_agent: &str) -> Result<Option<GitHubRelease>> {
    let agent = crate::net::agent(GITHUB_RELEASES_API, |cfg| {
        cfg.timeout_global(Some(RELEASE_CHECK_TIMEOUT))
            .http_status_as_error(false)
    });
    let mut response = agent
        .get(GITHUB_RELEASES_API)
        .header("User-Agent", user_agent)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| eyre!("{}", crate::net::unreachable(GITHUB_RELEASES_API, &error)))?;
    let status = response.status().as_u16();
    if status == 404 {
        return Ok(None);
    }
    if status != 200 {
        return Err(eyre!("GitHub releases returned HTTP {status}"));
    }
    let body = response
        .body_mut()
        .read_to_string()
        .wrap_err("could not read GitHub release response")?;
    let release: GitHubRelease =
        serde_json::from_str(&body).wrap_err("could not parse GitHub release response")?;
    Ok(Some(release))
}

/// Checks downloaded installer size and (when provided) SHA-256 digest.
pub(super) fn verify_download(path: &Path, expected_size: u64, sha256: Option<&str>) -> Result<()> {
    let actual_size = fs::metadata(path)?.len();
    if actual_size != expected_size {
        bail!("Downloaded installer size mismatch ({actual_size} bytes, expected {expected_size})");
    }
    if let Some(expected) = sha256 {
        let actual = crate::transcription::models::sha256_hex(path, None)?;
        if actual != expected {
            bail!("Downloaded installer checksum mismatch (SHA-256 verification failed)");
        }
    }
    Ok(())
}

/// Removes a partial or final installer file, ignoring missing files.
pub(super) fn cleanup_file(path: &Path) {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "could not remove installer file");
        }
    }
}

/// Verifies `partial`, deletes both `partial` and `final_path` on failure, and
/// atomically moves `partial` into `final_path` on success.
pub(super) fn verify_and_finalize(
    partial: &Path,
    final_path: &Path,
    expected_size: u64,
    sha256: Option<&str>,
) -> Result<PathBuf> {
    if let Err(error) = verify_download(partial, expected_size, sha256) {
        cleanup_file(partial);
        cleanup_file(final_path);
        return Err(error);
    }
    // Windows rename fails if the destination already exists.
    cleanup_file(final_path);
    if let Err(error) = fs::rename(partial, final_path) {
        cleanup_file(partial);
        return Err(error).wrap_err("Could not finalize downloaded installer");
    }
    Ok(final_path.to_path_buf())
}

fn progress_percent(downloaded: u64, total: u64) -> u8 {
    if total == 0 {
        return 0;
    }
    downloaded.saturating_mul(100).saturating_div(total).min(99) as u8
}

/// Streams `asset.url` to `<dir>/<asset.name>.partial`, updates `on_progress`
/// (0..=99), verifies size + SHA-256, and moves it to `<dir>/<asset.name>`.
pub(super) fn download_and_verify(
    asset: &ReleaseAsset,
    user_agent: &str,
    dir: &Path,
    canceled: &AtomicBool,
    mut on_progress: impl FnMut(u8),
) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    let partial = dir.join(format!("{}.partial", asset.name));
    let final_path = dir.join(&asset.name);
    cleanup_file(&partial);

    let agent = crate::net::agent(&asset.url, |cfg| {
        cfg.timeout_global(Some(DOWNLOAD_TIMEOUT))
            .http_status_as_error(false)
    });
    let mut response = agent
        .get(&asset.url)
        .header("User-Agent", user_agent)
        .call()
        .map_err(|error| eyre!("{}", crate::net::unreachable(&asset.url, &error)))?;
    let status = response.status().as_u16();
    if status != 200 {
        bail!("Update download failed (HTTP {status})");
    }

    let download_result = (|| -> Result<()> {
        let mut reader = response.body_mut().with_config().limit(u64::MAX).reader();
        let mut writer = BufWriter::new(File::create(&partial)?);
        let mut buffer = vec![0u8; DOWNLOAD_BUFFER_BYTES];
        let mut downloaded = 0u64;
        let mut last_percent = 0u8;
        loop {
            if canceled.load(Ordering::Acquire) {
                bail!("Update download canceled");
            }
            let read = reader.read(&mut buffer).map_err(|error| {
                eyre!(
                    "{}",
                    crate::net::unreachable(&asset.url, &ureq::Error::Io(error))
                )
            })?;
            if read == 0 {
                break;
            }
            downloaded = downloaded.saturating_add(read as u64);
            if downloaded > asset.size {
                bail!("Downloaded installer exceeded expected size");
            }
            writer.write_all(&buffer[..read])?;
            let percent = progress_percent(downloaded, asset.size);
            if percent != last_percent {
                last_percent = percent;
                on_progress(percent);
            }
        }
        writer.flush()?;
        Ok(())
    })();

    if let Err(error) = download_result {
        cleanup_file(&partial);
        return Err(error);
    }
    if canceled.load(Ordering::Acquire) {
        cleanup_file(&partial);
        bail!("Update download canceled");
    }
    verify_and_finalize(&partial, &final_path, asset.size, asset.sha256.as_deref())
}

/// Launches the verified Windows installer silently and detached so it survives
/// `PrepareToInstall` terminating this process and relaunches Awaz afterwards.
#[cfg(target_os = "windows")]
pub(super) fn spawn_installer(installer: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

    let mut cmd = crate::desktop::background_process::command(installer);
    cmd.args([
        "/VERYSILENT",
        "/SUPPRESSMSGBOXES",
        "/NORESTART",
        "/RELAUNCH=1",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    if let Some(home) = std::env::var_os("USERPROFILE") {
        cmd.current_dir(home);
    }
    let base_flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW;
    cmd.creation_flags(base_flags | CREATE_BREAKAWAY_FROM_JOB)
        .spawn()
        .or_else(|_| cmd.creation_flags(base_flags).spawn())
        .wrap_err("Could not launch the Awaz installer")?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub(super) fn spawn_installer(_installer: &Path) -> Result<()> {
    Err(eyre!(
        "In-app installer updates are only supported on Windows"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_asset(name: &str, url: &str, size: u64, digest: Option<&str>) -> GitHubAsset {
        GitHubAsset {
            name: name.into(),
            browser_download_url: url.into(),
            size,
            digest: digest.map(str::to_owned),
        }
    }

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "awaz-github-updater-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn pick_installer_asset_matches_arch_version_and_github_origin() {
        let sha = "Ab".repeat(32);
        let digest = format!("sha256:{sha}");
        let x64_url = format!("{GITHUB_DOWNLOAD_PREFIX}v1.5.8/AwazSetup-1.5.8-windows-x64.exe");
        let arm64_url = format!("{GITHUB_DOWNLOAD_PREFIX}v1.5.8/AwazSetup-1.5.8-windows-arm64.exe");
        let assets = vec![
            sample_asset(
                "SHA256SUMS",
                &format!("{GITHUB_DOWNLOAD_PREFIX}v1.5.8/SHA256SUMS"),
                100,
                None,
            ),
            sample_asset(
                "AwazSetup-1.5.8-windows-x64.exe",
                &x64_url,
                1234,
                Some(&digest),
            ),
            sample_asset(
                "AwazSetup-1.5.8-windows-arm64.exe",
                &arm64_url,
                5678,
                Some("bad-digest"),
            ),
        ];

        let x64 = pick_installer_asset(&assets, "v1.5.8", "x86_64").expect("x64 asset");
        assert_eq!(x64.name, "AwazSetup-1.5.8-windows-x64.exe");
        assert_eq!(x64.url, x64_url);
        assert_eq!(x64.size, 1234);
        assert_eq!(x64.sha256, Some("ab".repeat(32)));

        let arm64 = pick_installer_asset(&assets, "1.5.8", "aarch64").expect("arm64 asset");
        assert_eq!(arm64.name, "AwazSetup-1.5.8-windows-arm64.exe");
        assert_eq!(arm64.size, 5678);
        assert_eq!(
            arm64.sha256, None,
            "invalid digest keeps asset with sha256=None"
        );

        assert!(pick_installer_asset(&assets, "1.5.8", "riscv64").is_none());
        assert!(pick_installer_asset(&assets, "1.5.9", "x86_64").is_none());

        let evil = vec![sample_asset(
            "AwazSetup-1.5.8-windows-x64.exe",
            "https://evil.example/AwazSetup-1.5.8-windows-x64.exe",
            1234,
            Some(&digest),
        )];
        assert!(pick_installer_asset(&evil, "1.5.8", "x86_64").is_none());

        let empty = vec![sample_asset(
            "AwazSetup-1.5.8-windows-x64.exe",
            &x64_url,
            0,
            None,
        )];
        assert!(pick_installer_asset(&empty, "1.5.8", "x86_64").is_none());

        let no_digest = vec![sample_asset(
            "AwazSetup-1.5.8-windows-x64.exe",
            &x64_url,
            42,
            None,
        )];
        let picked = pick_installer_asset(&no_digest, "1.5.8", "x86_64").expect("no-digest asset");
        assert_eq!(picked.sha256, None);
    }

    #[test]
    fn verify_download_and_finalize_check_integrity_and_clean_up_failures() {
        let dir = temp_dir("verify");
        let partial = dir.join("AwazSetup-1.5.8-windows-x64.exe.partial");
        let final_path = dir.join("AwazSetup-1.5.8-windows-x64.exe");
        fs::write(&partial, b"installer-bytes").unwrap();
        let sha = crate::transcription::models::sha256_hex(&partial, None).unwrap();

        // Correct size + sha passes.
        assert!(verify_download(&partial, 15, Some(&sha)).is_ok());
        // No sha + correct size passes.
        assert!(verify_download(&partial, 15, None).is_ok());
        // Size mismatch fails.
        assert!(verify_download(&partial, 16, Some(&sha)).is_err());
        // SHA mismatch fails.
        assert!(verify_download(&partial, 15, Some(&"0".repeat(64))).is_err());

        // Failed finalize deletes both partial and any stale final file.
        fs::write(&final_path, b"stale").unwrap();
        assert!(verify_and_finalize(&partial, &final_path, 15, Some(&"0".repeat(64))).is_err());
        assert!(
            !partial.exists(),
            "partial file must be deleted on verify failure"
        );
        assert!(
            !final_path.exists(),
            "final file must be deleted on verify failure"
        );

        // Successful finalize renames partial -> final.
        fs::write(&partial, b"installer-bytes").unwrap();
        let finalized = verify_and_finalize(&partial, &final_path, 15, Some(&sha)).unwrap();
        assert_eq!(finalized, final_path);
        assert!(!partial.exists());
        assert!(final_path.exists());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn progress_percent_caps_at_99_until_verified() {
        assert_eq!(progress_percent(0, 100), 0);
        assert_eq!(progress_percent(42, 100), 42);
        assert_eq!(progress_percent(100, 100), 99);
        assert_eq!(progress_percent(0, 0), 0);
    }
}
