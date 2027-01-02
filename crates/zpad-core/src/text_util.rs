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

/// Detects `(tab_size, hard_tabs)` from the leading whitespace of up to 500
/// indented lines. Falls back to `(default_tab_size, false)` when inconclusive.
pub fn detect_indent(text: &str, default_tab_size: usize) -> (usize, bool) {
    let fallback = default_tab_size.clamp(1, 8);
    let mut tab_lines = 0usize;
    let mut space_lines = 0usize;
    let mut prev_spaces = 0usize;
    let mut diff_counts = [0usize; 9]; // indices 2, 4, 8 used
    let mut abs_counts = [0usize; 9];
    let mut scanned = 0usize;

    for line in text.lines() {
        if scanned >= 500 {
            break;
        }
        let trimmed_start = line.trim_start_matches([' ', '\t']);
        if trimmed_start.is_empty() || trimmed_start.len() == line.len() {
            continue;
        }
        // Skip typical block-comment continuation lines like ` * foo`
        if trimmed_start.starts_with('*') && line.starts_with(' ') {
            continue;
        }
        scanned += 1;
        if line.starts_with('\t') {
            tab_lines += 1;
            prev_spaces = 0;
            continue;
        }
        let spaces = line.bytes().take_while(|b| *b == b' ').count();
        space_lines += 1;
        let diff = spaces.abs_diff(prev_spaces);
        prev_spaces = spaces;
        for step in [2usize, 4, 8] {
            if diff == step {
                diff_counts[step] += 1;
            }
            if spaces > 0 && spaces % step == 0 {
                abs_counts[step] += 1;
            }
        }
    }

    if tab_lines == 0 && space_lines == 0 {
        return (fallback, false);
    }
    if tab_lines > space_lines {
        return (fallback, true);
    }

    let best_diff = [2usize, 4, 8]
        .into_iter()
        .filter(|s| diff_counts[*s] > 0)
        .max_by_key(|s| (diff_counts[*s], *s));
    if let Some(step) = best_diff {
        return (step, false);
    }
    // Fall back to largest clean divisor across indented lines.
    if abs_counts[4] > 0 && abs_counts[4] == space_lines {
        return (4, false);
    }
    if abs_counts[2] > 0 && abs_counts[2] == space_lines {
        return (2, false);
    }
    if abs_counts[8] > 0 && abs_counts[8] == space_lines {
        return (8, false);
    }
    (fallback, false)
}

/// Converts only leading whitespace on each line between tabs and spaces.
pub fn convert_leading_indent(text: &str, tab_size: usize, to_tabs: bool) -> String {
    let width = tab_size.clamp(1, 8);
    let mut out = String::with_capacity(text.len());
    for (idx, chunk) in text.split_inclusive('\n').enumerate() {
        let _ = idx;
        let (line, nl) = match chunk.strip_suffix('\n') {
            Some(l) => (l, "\n"),
            None => (chunk, ""),
        };
        let mut col = 0usize;
        let mut prefix_bytes = 0usize;
        for b in line.bytes() {
            match b {
                b' ' => {
                    col += 1;
                    prefix_bytes += 1;
                }
                b'\t' => {
                    col += width - (col % width);
                    prefix_bytes += 1;
                }
                _ => break,
            }
        }
        if prefix_bytes > 0 {
            if to_tabs {
                let tabs = col / width;
                let rem = col % width;
                for _ in 0..tabs {
                    out.push('\t');
                }
                for _ in 0..rem {
                    out.push(' ');
                }
            } else {
                for _ in 0..col {
                    out.push(' ');
                }
            }
        }
        out.push_str(&line[prefix_bytes..]);
        out.push_str(nl);
    }
    out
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

    #[test]
    fn detect_indent_identifies_tabs_and_space_widths() {
        assert_eq!(detect_indent("no indent\nplain\n", 4), (4, false));
        assert_eq!(detect_indent("fn a() {\n\tif x {\n\t\treturn;\n\t}\n}\n", 4), (4, true));
        assert_eq!(detect_indent("{\n  \"a\": {\n    \"b\": 1\n  }\n}\n", 4), (2, false));
        assert_eq!(detect_indent("def f():\n    if x:\n        pass\n", 2), (4, false));
    }

    #[test]
    fn convert_leading_indent_preserves_inner_whitespace_and_newlines() {
        let tabbed = "fn a() {\n\tlet s = \"a\tb\";\n\t\tx();\n}";
        let spaced = convert_leading_indent(tabbed, 4, false);
        assert_eq!(spaced, "fn a() {\n    let s = \"a\tb\";\n        x();\n}");
        let back = convert_leading_indent(&spaced, 4, true);
        assert_eq!(back, tabbed);
        assert_eq!(convert_leading_indent("  a\n    b\n", 4, true), "  a\n\tb\n");
    }
}
