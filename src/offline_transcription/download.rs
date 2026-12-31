//! Model download, SHA-256 verification, gunzip, atomic-ish installation, and
//! deletion for Offline TinyASR Hindi (`TelegramMessenger/TinyASR`, Apache-2.0).

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};

const ASR_URL: &str = "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/hi-mr-ur.tzf.gz";
const ASR_FILENAME: &str = "hi-mr-ur.tzf";
const ASR_GZ_BYTES: u64 = 31_845_582;
const ASR_GZ_SHA256: &str = "e3e961db0dfb0fc7508b70015280a1e7aae97d5a458840ca08b7d475e59a94ed";

const VAD_URL: &str = "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/silero_vad.onnx.gz";
const VAD_FILENAME: &str = "silero_vad.onnx";
const VAD_GZ_BYTES: u64 = 1_936_861;
const VAD_GZ_SHA256: &str = "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13";

pub(crate) const TOTAL_DOWNLOAD_BYTES: u64 = ASR_GZ_BYTES + VAD_GZ_BYTES;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);
const COPY_BUF_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy)]
struct ModelAsset {
    url: &'static str,
    filename: &'static str,
    expected_gz_bytes: u64,
    expected_gz_sha256: &'static str,
}

const ASSETS: [ModelAsset; 2] = [
    ModelAsset {
        url: ASR_URL,
        filename: ASR_FILENAME,
        expected_gz_bytes: ASR_GZ_BYTES,
        expected_gz_sha256: ASR_GZ_SHA256,
    },
    ModelAsset {
        url: VAD_URL,
        filename: VAD_FILENAME,
        expected_gz_bytes: VAD_GZ_BYTES,
        expected_gz_sha256: VAD_GZ_SHA256,
    },
];

/// Directory holding installed offline TinyASR model files.
pub(crate) fn offline_dir() -> Result<PathBuf, String> {
    crate::app_paths::models_dir()
        .map(|dir| dir.join("offline"))
        .map_err(|error| format!("Could not locate the models directory: {error:#}"))
}

pub(crate) fn asr_path() -> Result<PathBuf, String> {
    Ok(offline_dir()?.join(ASR_FILENAME))
}

pub(crate) fn vad_path() -> Result<PathBuf, String> {
    Ok(offline_dir()?.join(VAD_FILENAME))
}

fn non_empty_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
}

/// True when both `hi-mr-ur.tzf` and `silero_vad.onnx` are present and
/// non-empty on disk.
pub(crate) fn is_downloaded() -> bool {
    let Ok(dir) = offline_dir() else {
        return false;
    };
    is_downloaded_in(&dir)
}

fn is_downloaded_in(dir: &Path) -> bool {
    non_empty_file(&dir.join(ASR_FILENAME)) && non_empty_file(&dir.join(VAD_FILENAME))
}

/// Total on-disk size in bytes of the installed offline model files.
pub(crate) fn installed_bytes() -> u64 {
    let Ok(dir) = offline_dir() else {
        return 0;
    };
    let asr = fs::metadata(dir.join(ASR_FILENAME)).map_or(0, |m| m.len());
    let vad = fs::metadata(dir.join(VAD_FILENAME)).map_or(0, |m| m.len());
    asr.saturating_add(vad)
}

/// Downloads, SHA-256-verifies, gunzips, and installs both TinyASR model files
/// into `app_paths::models_dir()/offline/`, reporting integer progress `0..=100`.
pub(crate) fn download_models(mut on_progress: impl FnMut(u8)) -> Result<(), String> {
    let dir = offline_dir()?;
    fs::create_dir_all(&dir)
        .map_err(|error| format!("Could not create offline models directory: {error}"))?;
    on_progress(0);
    let mut completed_bytes = 0u64;
    for asset in ASSETS {
        download_and_install_asset(&dir, asset, completed_bytes, &mut on_progress)?;
        completed_bytes = completed_bytes.saturating_add(asset.expected_gz_bytes);
    }
    on_progress(100);
    Ok(())
}

fn download_and_install_asset(
    dir: &Path,
    asset: ModelAsset,
    completed_bytes: u64,
    on_progress: &mut impl FnMut(u8),
) -> Result<(), String> {
    let final_path = dir.join(asset.filename);
    let gz_part = dir.join(format!("{}.gz.part", asset.filename));
    let out_part = dir.join(format!("{}.part", asset.filename));
    let _ = fs::remove_file(&gz_part);
    let _ = fs::remove_file(&out_part);

    let agent = crate::net::agent(asset.url, |config| {
        config
            .http_status_as_error(false)
            .timeout_global(Some(DOWNLOAD_TIMEOUT))
    });
    let mut response = agent
        .get(asset.url)
        .call()
        .map_err(|error| crate::net::unreachable(asset.url, &error))?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!(
            "Download of {} failed with HTTP {status}.",
            asset.filename
        ));
    }

    let result = (|| -> Result<(), String> {
        let mut reader = response.body_mut().as_reader();
        let mut gz_file = File::create(&gz_part)
            .map_err(|error| format!("Could not create temporary download file: {error}"))?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; COPY_BUF_BYTES];
        let mut asset_bytes = 0u64;
        let mut last_pct = u8::MAX;
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|error| format!("Download interrupted for {}: {error}", asset.filename))?;
            if n == 0 {
                break;
            }
            gz_file.write_all(&buf[..n]).map_err(|error| {
                format!("Could not write download for {}: {error}", asset.filename)
            })?;
            hasher.update(&buf[..n]);
            asset_bytes = asset_bytes.saturating_add(n as u64);
            let done = completed_bytes.saturating_add(asset_bytes.min(asset.expected_gz_bytes));
            let pct = ((done.saturating_mul(99)) / TOTAL_DOWNLOAD_BYTES).min(99) as u8;
            if pct != last_pct {
                last_pct = pct;
                on_progress(pct);
            }
        }
        gz_file
            .flush()
            .map_err(|error| format!("Could not flush download for {}: {error}", asset.filename))?;
        drop(gz_file);

        let actual_sha = hex_lower(&hasher.finalize());
        verify_sha256(
            asset.filename,
            &actual_sha,
            asset.expected_gz_sha256,
            &gz_part,
        )?;
        gunzip_and_replace(&gz_part, &out_part, &final_path, asset.filename)?;
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&gz_part);
        let _ = fs::remove_file(&out_part);
    }
    result
}

fn verify_sha256(
    filename: &str,
    actual: &str,
    expected: &str,
    gz_part: &Path,
) -> Result<(), String> {
    if !actual.eq_ignore_ascii_case(expected) {
        let _ = fs::remove_file(gz_part);
        return Err(format!(
            "SHA-256 mismatch for {filename}. Expected {expected}, got {actual}. Deleted corrupt download."
        ));
    }
    Ok(())
}

fn gunzip_and_replace(
    gz_part: &Path,
    out_part: &Path,
    final_path: &Path,
    filename: &str,
) -> Result<(), String> {
    let gz_file = File::open(gz_part)
        .map_err(|error| format!("Could not open verified archive for {filename}: {error}"))?;
    let mut decoder = GzDecoder::new(gz_file);
    let mut out_file = File::create(out_part)
        .map_err(|error| format!("Could not create extracted file for {filename}: {error}"))?;
    let written = io::copy(&mut decoder, &mut out_file)
        .map_err(|error| format!("Could not extract {filename}: {error}"))?;
    out_file
        .flush()
        .map_err(|error| format!("Could not flush extracted file for {filename}: {error}"))?;
    drop(out_file);
    drop(decoder);
    let _ = fs::remove_file(gz_part);
    if written == 0 {
        return Err(format!("Extracted {filename} was empty."));
    }
    #[cfg(windows)]
    if final_path.exists() {
        let _ = fs::remove_file(final_path);
    }
    fs::rename(out_part, final_path)
        .map_err(|error| format!("Could not install {filename}: {error}"))?;
    Ok(())
}

/// Drops any cached in-memory model and deletes both offline model files (plus
/// leftover `.part` files).
pub(crate) fn delete_models() -> Result<(), String> {
    super::engine::clear_cache();
    let dir = offline_dir()?;
    delete_models_in(&dir)
}

fn delete_models_in(dir: &Path) -> Result<(), String> {
    for name in [
        ASR_FILENAME,
        VAD_FILENAME,
        "hi-mr-ur.tzf.gz.part",
        "hi-mr-ur.tzf.part",
        "silero_vad.onnx.gz.part",
        "silero_vad.onnx.part",
    ] {
        let path = dir.join(name);
        if path.exists() {
            fs::remove_file(&path)
                .map_err(|error| format!("Could not remove {}: {error}", path.display()))?;
        }
    }
    Ok(())
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("awaz-offline-{label}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn verify_sha256_deletes_corrupt_file_on_mismatch() {
        let dir = temp_dir("sha-mismatch");
        let gz = dir.join("hi-mr-ur.tzf.gz.part");
        fs::write(&gz, b"corrupt").unwrap();
        let err = verify_sha256("hi-mr-ur.tzf", "deadbeef", ASR_GZ_SHA256, &gz).unwrap_err();
        assert!(err.contains("SHA-256 mismatch"));
        assert!(!gz.exists(), "corrupt file must be deleted on mismatch");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gunzip_installs_and_delete_removes_both_files() {
        let dir = temp_dir("gunzip");
        let gz = dir.join("sample.gz.part");
        let out_part = dir.join("sample.part");
        let final_path = dir.join(ASR_FILENAME);
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(b"tinyasr-test-payload").unwrap();
        let compressed = enc.finish().unwrap();
        let sha = hex_lower(&Sha256::digest(&compressed));
        fs::write(&gz, &compressed).unwrap();

        verify_sha256(ASR_FILENAME, &sha, &sha, &gz).unwrap();
        gunzip_and_replace(&gz, &out_part, &final_path, ASR_FILENAME).unwrap();
        assert_eq!(fs::read(&final_path).unwrap(), b"tinyasr-test-payload");
        assert!(!gz.exists());
        assert!(!out_part.exists());
        assert!(!is_downloaded_in(&dir));

        fs::write(dir.join(VAD_FILENAME), b"vad").unwrap();
        assert!(is_downloaded_in(&dir));

        delete_models_in(&dir).unwrap();
        assert!(!is_downloaded_in(&dir));
        let _ = fs::remove_dir_all(&dir);
    }
}
