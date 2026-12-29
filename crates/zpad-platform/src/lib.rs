pub mod spell_check;
pub mod windows_shell;

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsTheme {
    Dark,
    Light,
}

/// Resolves the first existing file argument passed via CLI relative to `cwd`.
pub fn resolve_cli_file_arg<I, S>(args: I, cwd: Option<&Path>) -> Option<PathBuf>
where
    I: IntoIterator<Item = S>,
    S: AsRef<Path>,
{
    args.into_iter()
        .skip(1)
        .map(|arg| {
            let p = arg.as_ref();
            if p.is_absolute() {
                p.to_path_buf()
            } else if let Some(base) = cwd {
                base.join(p)
            } else {
                p.to_path_buf()
            }
        })
        .find(|p| p.is_file())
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

/// Release-only one-shot autostart marker helper.
/// Prevents debug builds from registering transient `target/debug/*.exe` startup entries.
pub fn should_initialize_autostart(marker_path: &Path) -> bool {
    !cfg!(debug_assertions) && !marker_path.exists()
}

pub fn mark_autostart_initialized(marker_path: &Path) -> std::io::Result<()> {
    if let Some(parent) = marker_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(marker_path, b"1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_cli_skips_missing_files() {
        let missing = resolve_cli_file_arg(["z-pad.exe", "definitely-does-not-exist-12345.md"], None);
        assert!(missing.is_none());
    }
}
