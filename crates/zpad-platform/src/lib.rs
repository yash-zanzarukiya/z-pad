pub mod file_watcher;
pub mod global_hotkey;
pub mod spell_check;
pub mod updater;
pub mod windows_shell;

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsTheme {
    Dark,
    Light,
}

/// Resolves the first file path argument (existing or non-existent, excluding
/// flags and directories) passed via CLI relative to `cwd`.
pub fn resolve_cli_file_arg<I, S>(args: I, cwd: Option<&Path>) -> Option<PathBuf>
where
    I: IntoIterator<Item = S>,
    S: AsRef<Path>,
{
    let mut after_double_dash = false;
    for arg in args.into_iter().skip(1) {
        let p = arg.as_ref();
        let raw = p.as_os_str();
        if raw.is_empty() {
            continue;
        }
        if !after_double_dash && let Some(s) = p.to_str() {
            if s == "--" {
                after_double_dash = true;
                continue;
            }
            if s.starts_with('-') {
                continue;
            }
        }
        let resolved = if p.is_absolute() {
            p.to_path_buf()
        } else if let Some(base) = cwd {
            base.join(p)
        } else {
            p.to_path_buf()
        };
        if !resolved.is_dir() {
            return Some(resolved);
        }
    }
    None
}

/// Detects the current OS light/dark theme preference without flashing a console window.
pub fn detect_os_is_dark() -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if let Ok(o) = out
            && o.status.success()
        {
            let stdout = String::from_utf8_lossy(&o.stdout);
            if stdout.contains("0x1") {
                return false;
            }
            if stdout.contains("0x0") {
                return true;
            }
        }
        true
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}

/// Opens an external URL or file with the OS default handler.
pub fn open_external(target: &str) -> anyhow::Result<()> {
    open::that(target).map_err(|e| anyhow::anyhow!("failed to open '{target}': {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_cli_accepts_nonexistent_files_and_skips_flags_and_dirs() {
        let cwd = std::env::temp_dir();
        let target = "zpad-nonexistent-cli-test-12345.md";
        let resolved = resolve_cli_file_arg(["zp.exe", "--flag", target], Some(&cwd));
        assert_eq!(resolved, Some(cwd.join(target)));

        let dir_only = resolve_cli_file_arg(["zp.exe", &cwd.to_string_lossy()], Some(&cwd));
        assert!(dir_only.is_none());

        let dash_file = resolve_cli_file_arg(["zp.exe", "--", "-notes.md"], Some(&cwd));
        assert_eq!(dash_file, Some(cwd.join("-notes.md")));
    }
}
