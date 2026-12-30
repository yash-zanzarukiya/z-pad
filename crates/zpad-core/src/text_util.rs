//! Pure path, filename, and editor jump-target helpers (no filesystem I/O).

use std::path::{Path, PathBuf};

/// Strips the Windows extended-length verbatim prefix (`\\?\`) while preserving UNC paths (`\\?\UNC\...`).
pub fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Some(s) = path.to_str()
        && let Some(rest) = s.strip_prefix(r"\\?\")
        && !rest.starts_with(r"UNC\")
    {
        return PathBuf::from(rest);
    }
    path
}

/// Compares two already-normalized paths (case-insensitive and slash-normalized on Windows).
pub fn normalized_paths_match(a: &Path, b: &Path) -> bool {
    let na = strip_windows_verbatim_prefix(a.to_path_buf());
    let nb = strip_windows_verbatim_prefix(b.to_path_buf());
    #[cfg(target_os = "windows")]
    {
        na.to_string_lossy()
            .replace('/', "\\")
            .eq_ignore_ascii_case(&nb.to_string_lossy().replace('/', "\\"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        na == nb
    }
}

/// Replaces characters disallowed in Windows filenames and falls back to `"note.md"` when empty.
pub fn sanitize_suggested_filename(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c: char| c == ' ' || c == '.');
    if trimmed.is_empty() {
        "note.md".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Parses a 1-based `line` or `line:col` (also accepts `line,col`) jump target,
/// clamping the line number into `1..=line_count`.
pub fn parse_line_col(raw: &str, line_count: usize) -> Option<(usize, usize)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || line_count == 0 {
        return None;
    }
    let (line_str, col_str) = match trimmed.split_once(':').or_else(|| trimmed.split_once(',')) {
        Some((l, c)) => (l.trim(), Some(c.trim())),
        None => (trimmed, None),
    };
    let line_1: usize = line_str.parse().ok()?;
    let col_1: usize = match col_str {
        Some(c) if !c.is_empty() => c.parse().ok()?,
        _ => 1,
    };
    Some((line_1.clamp(1, line_count), col_1.max(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_line_col_handles_formats_and_clamps() {
        assert_eq!(parse_line_col("12", 50), Some((12, 1)));
        assert_eq!(parse_line_col(" 12:8 ", 50), Some((12, 8)));
        assert_eq!(parse_line_col("12,4", 50), Some((12, 4)));
        assert_eq!(parse_line_col("999", 50), Some((50, 1)));
        assert_eq!(parse_line_col("0:0", 50), Some((1, 1)));
        assert_eq!(parse_line_col("", 50), None);
        assert_eq!(parse_line_col("abc", 50), None);
        assert_eq!(parse_line_col("5", 0), None);
    }

    #[test]
    fn sanitize_suggested_filename_strips_invalid_chars() {
        assert_eq!(sanitize_suggested_filename("foo:bar/baz?*"), "foo-bar-baz--");
        assert_eq!(sanitize_suggested_filename("   ...  "), "note.md");
        assert_eq!(sanitize_suggested_filename("draft.txt"), "draft.txt");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn strip_verbatim_and_match_paths_on_windows() {
        assert_eq!(
            strip_windows_verbatim_prefix(PathBuf::from(r"\\?\C:\Temp\note.md")),
            PathBuf::from(r"C:\Temp\note.md")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(PathBuf::from(r"\\?\UNC\server\share\note.md")),
            PathBuf::from(r"\\?\UNC\server\share\note.md")
        );
        assert!(normalized_paths_match(
            Path::new(r"C:\Temp\Note.md"),
            Path::new(r"c:/temp/note.md")
        ));
    }
}
