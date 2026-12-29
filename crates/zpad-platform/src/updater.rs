//! GitHub Releases update checker, SHA-256-verified downloader, and silent Inno Setup launcher.

use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use zpad_core::{RELEASES_LATEST_API, UpdateInfo, parse_latest_release, parse_sha256_for_asset};

const MAX_INSTALLER_BYTES: u64 = 200 * 1024 * 1024;

fn build_client(timeout: Duration, current_version: &str) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(format!("ZPad/{current_version}"))
        .timeout(timeout)
        .build()
        .map_err(|e| format!("HTTP client init failed: {e}"))
}

/// Checks GitHub Releases for a strictly newer stable installer release.
/// Returns `Ok(None)` when already up to date (or if no published release exists yet — HTTP 404).
pub fn check_for_update(current_version: &str) -> Result<Option<UpdateInfo>, String> {
    let client = build_client(Duration::from_secs(10), current_version)?;
    let resp = client
        .get(RELEASES_LATEST_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("Update check failed: {e}"))?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("GitHub returned HTTP {}", resp.status()));
    }

    let body = resp
        .text()
        .map_err(|e| format!("Failed reading update response: {e}"))?;
    parse_latest_release(&body, current_version)
}

/// Downloads the release installer to `%TEMP%\z-pad-updates\` and verifies its SHA-256
/// against `SHA256SUMS.txt`. Refuses unverified downloads when checksums are missing.
pub fn download_and_verify_installer(
    info: &UpdateInfo,
    current_version: &str,
) -> Result<PathBuf, String> {
    let checksums_url = info
        .checksums_url
        .as_deref()
        .ok_or_else(|| "Release is missing SHA256SUMS.txt; refusing unverified download".to_string())?;

    if !info.installer_url.starts_with("https://") || !checksums_url.starts_with("https://") {
        return Err("Refusing non-HTTPS update URL".to_string());
    }

    let client = build_client(Duration::from_secs(120), current_version)?;

    let sums_resp = client
        .get(checksums_url)
        .send()
        .map_err(|e| format!("Failed downloading checksums: {e}"))?;
    if !sums_resp.status().is_success() {
        return Err(format!("Checksum download returned HTTP {}", sums_resp.status()));
    }
    let sums_text = sums_resp
        .text()
        .map_err(|e| format!("Failed reading checksums: {e}"))?;
    let expected = parse_sha256_for_asset(&sums_text, &info.installer_name)
        .ok_or_else(|| format!("SHA-256 entry for {} not found in SHA256SUMS.txt", info.installer_name))?;

    let safe_name = Path::new(&info.installer_name)
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Invalid installer filename".to_string())?;

    let dir = std::env::temp_dir().join("z-pad-updates");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed creating temp update dir: {e}"))?;
    let part_path = dir.join(format!("{safe_name}.part"));
    let final_path = dir.join(safe_name);

    let mut resp = client
        .get(&info.installer_url)
        .send()
        .map_err(|e| format!("Failed downloading installer: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Installer download returned HTTP {}", resp.status()));
    }

    let mut file = File::create(&part_path)
        .map_err(|e| format!("Failed creating temp installer file: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;

    loop {
        let n = resp
            .read(&mut buf)
            .map_err(|e| {
                let _ = fs::remove_file(&part_path);
                format!("Download interrupted: {e}")
            })?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > MAX_INSTALLER_BYTES {
            drop(file);
            let _ = fs::remove_file(&part_path);
            return Err("Installer exceeds maximum allowed size".to_string());
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| {
            let _ = fs::remove_file(&part_path);
            format!("Failed writing installer: {e}")
        })?;
    }
    file.sync_all().map_err(|e| {
        let _ = fs::remove_file(&part_path);
        format!("Failed flushing installer: {e}")
    })?;
    drop(file);

    let actual = hex::encode(hasher.finalize());
    if !actual.eq_ignore_ascii_case(&expected) {
        let _ = fs::remove_file(&part_path);
        return Err(format!(
            "SHA-256 verification failed (expected {expected}, got {actual})"
        ));
    }

    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    fs::rename(&part_path, &final_path).map_err(|e| {
        let _ = fs::remove_file(&part_path);
        format!("Failed finalizing installer: {e}")
    })?;

    Ok(final_path)
}

/// Launches a verified Inno Setup installer silently and requests relaunch via `/RELAUNCH=1`.
pub fn launch_silent_installer(installer_path: &Path) -> anyhow::Result<()> {
    std::process::Command::new(installer_path)
        .args([
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/CLOSEAPPLICATIONS",
            "/FORCECLOSEAPPLICATIONS",
            "/RELAUNCH=1",
        ])
        .spawn()
        .map_err(|e| anyhow::anyhow!("Failed launching installer '{}': {e}", installer_path.display()))?;
    Ok(())
}
