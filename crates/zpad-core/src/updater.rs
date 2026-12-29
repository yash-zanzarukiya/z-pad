//! Pure GitHub Releases update-check logic (semver, asset selection, SHA-256 parsing).

use serde::Deserialize;

pub const GITHUB_REPO: &str = "yash-zanzarukiya/z-pad";
pub const RELEASES_LATEST_API: &str =
    "https://api.github.com/repos/yash-zanzarukiya/z-pad/releases/latest";
pub const CHECKSUMS_ASSET_NAME: &str = "SHA256SUMS.txt";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub tag: String,
    pub html_url: String,
    pub installer_name: String,
    pub installer_url: String,
    pub checksums_url: Option<String>,
    pub release_notes: String,
}

#[derive(Debug, Deserialize)]
struct ReleasePayload {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

/// Parses a strict `major.minor.patch` version (optional leading `v`/`V`).
/// Returns `None` for pre-release suffixes so users never auto-upgrade to betas/RCs.
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let s = raw.trim().strip_prefix(['v', 'V']).unwrap_or(raw.trim());
    let mut parts = s.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(next)) => next > cur,
        _ => false,
    }
}

/// Parses GitHub's `/releases/latest` JSON and returns `Some(UpdateInfo)` only when
/// the release is stable, strictly newer than `current_version`, and contains a
/// `ZPad-Setup-*.exe` installer asset.
pub fn parse_latest_release(json: &str, current_version: &str) -> Result<Option<UpdateInfo>, String> {
    let payload: ReleasePayload =
        serde_json::from_str(json).map_err(|e| format!("Invalid release JSON: {e}"))?;

    if payload.draft || payload.prerelease {
        return Ok(None);
    }

    let Some((maj, min, patch)) = parse_semver(&payload.tag_name) else {
        return Ok(None);
    };
    if !is_newer_version(current_version, &payload.tag_name) {
        return Ok(None);
    }
    let normalized = format!("{maj}.{min}.{patch}");
    let expected_name = format!("ZPad-Setup-{normalized}.exe");

    let installer = payload
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(&expected_name))
        .or_else(|| {
            payload.assets.iter().find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.starts_with("zpad-setup-") && lower.ends_with(".exe")
            })
        });

    let Some(installer) = installer else {
        return Ok(None);
    };

    let checksums_url = payload
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(CHECKSUMS_ASSET_NAME))
        .map(|a| a.browser_download_url.clone());

    Ok(Some(UpdateInfo {
        version: normalized,
        tag: payload.tag_name,
        html_url: payload.html_url,
        installer_name: installer.name.clone(),
        installer_url: installer.browser_download_url.clone(),
        checksums_url,
        release_notes: payload.body.unwrap_or_default(),
    }))
}

/// Extracts the expected 64-char lowercase SHA-256 hex digest for `asset_name`
/// from a standard `SHA256SUMS.txt` file (supports `sha256sum`, binary `*name`, and two-space format).
pub fn parse_sha256_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    for line in sums_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut iter = trimmed.split_whitespace();
        let hash = iter.next()?;
        let name = iter.next()?;
        let name = name.strip_prefix('*').unwrap_or(name);
        if name.eq_ignore_ascii_case(asset_name)
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parsing_and_comparison() {
        assert_eq!(parse_semver("0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_semver("v1.12.3"), Some((1, 12, 3)));
        assert_eq!(parse_semver("v0.3.0-beta.1"), None);
        assert_eq!(parse_semver("1.2"), None);
        assert!(is_newer_version("0.2.0", "v0.2.1"));
        assert!(is_newer_version("0.2.0", "v1.0.0"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.3.0", "v0.2.9"));
        assert!(!is_newer_version("0.2.0", "v0.3.0-rc.1"));
    }

    #[test]
    fn parse_release_selects_installer_and_checksums() {
        let json = r#"{
            "tag_name": "v0.3.0",
            "html_url": "https://github.com/yash-zanzarukiya/z-pad/releases/tag/v0.3.0",
            "body": "Bug fixes",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "ZPad-Setup-0.3.0.exe",
                    "browser_download_url": "https://example.com/ZPad-Setup-0.3.0.exe"
                },
                {
                    "name": "SHA256SUMS.txt",
                    "browser_download_url": "https://example.com/SHA256SUMS.txt"
                }
            ]
        }"#;
        let info = parse_latest_release(json, "0.2.0")
            .unwrap()
            .expect("should detect update");
        assert_eq!(info.version, "0.3.0");
        assert_eq!(info.installer_name, "ZPad-Setup-0.3.0.exe");
        assert_eq!(
            info.checksums_url.as_deref(),
            Some("https://example.com/SHA256SUMS.txt")
        );
        assert!(parse_latest_release(json, "0.3.0").unwrap().is_none());
    }

    #[test]
    fn parse_release_skips_draft_and_prerelease() {
        let draft = r#"{"tag_name":"v9.0.0","draft":true,"assets":[{"name":"ZPad-Setup-9.0.0.exe","browser_download_url":"https://x"}]}"#;
        let pre = r#"{"tag_name":"v9.0.0","prerelease":true,"assets":[{"name":"ZPad-Setup-9.0.0.exe","browser_download_url":"https://x"}]}"#;
        assert!(parse_latest_release(draft, "0.2.0").unwrap().is_none());
        assert!(parse_latest_release(pre, "0.2.0").unwrap().is_none());
    }

    #[test]
    fn parse_sha256_supports_standard_and_binary_marker() {
        let sums = format!(
            "# comment\n{}  ZPad-Setup-0.3.0.exe\n{} *other.exe\n",
            "AB".repeat(32),
            "cd".repeat(32)
        );
        assert_eq!(
            parse_sha256_for_asset(&sums, "ZPad-Setup-0.3.0.exe"),
            Some("ab".repeat(32))
        );
        assert_eq!(
            parse_sha256_for_asset(&sums, "other.exe"),
            Some("cd".repeat(32))
        );
        assert_eq!(parse_sha256_for_asset(&sums, "missing.exe"), None);
    }
}
