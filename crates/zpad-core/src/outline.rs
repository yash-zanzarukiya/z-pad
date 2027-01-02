use crate::LanguageId;

/// A single navigable symbol or heading inside a file (1-based line number).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineEntry {
    pub line: usize,
    pub label: String,
    pub kind: &'static str,
}

/// Extracts a lightweight single-file outline for headings, tables, top-level keys,
/// and common declarations without requiring an LSP server.
pub fn extract_outline(text: &str, lang: LanguageId) -> Vec<OutlineEntry> {
    let mut entries = Vec::new();
    match lang {
        LanguageId::Markdown => extract_markdown(text, &mut entries),
        LanguageId::Json => extract_json_top_level(text, &mut entries),
        LanguageId::Toml => extract_toml(text, &mut entries),
        LanguageId::Yaml => extract_yaml_top_level(text, &mut entries),
        LanguageId::Rust => extract_rust(text, &mut entries),
        LanguageId::JavaScript | LanguageId::TypeScript | LanguageId::Tsx => {
            extract_js_ts(text, &mut entries)
        }
        LanguageId::Python => extract_python(text, &mut entries),
        LanguageId::Go => extract_go(text, &mut entries),
        LanguageId::C
        | LanguageId::Cpp
        | LanguageId::CSharp
        | LanguageId::Java
        | LanguageId::Kotlin
        | LanguageId::Swift
        | LanguageId::Zig
        | LanguageId::Php => extract_c_like(text, &mut entries),
        LanguageId::Lua => extract_lua(text, &mut entries),
        LanguageId::Ruby => extract_ruby(text, &mut entries),
        LanguageId::Shell | LanguageId::PowerShell => extract_shell(text, &mut entries),
        _ => extract_generic_fallback(text, &mut entries),
    }
    entries
}

fn push_entry(out: &mut Vec<OutlineEntry>, line_1: usize, kind: &'static str, label: &str) {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return;
    }
    out.push(OutlineEntry {
        line: line_1,
        label: trimmed.to_string(),
        kind,
    });
}

fn take_ident(s: &str) -> &str {
    s.trim_start()
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
        .next()
        .unwrap_or("")
}

fn extract_markdown(text: &str, out: &mut Vec<OutlineEntry>) {
    let mut in_fence = false;
    let mut fence_char = ' ';
    let mut fence_len = 0usize;
    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some(ch) = trimmed.chars().next()
            && (ch == '`' || ch == '~')
        {
            let run = trimmed.bytes().take_while(|b| *b == ch as u8).count();
            if run >= 3 {
                if !in_fence {
                    in_fence = true;
                    fence_char = ch;
                    fence_len = run;
                } else if ch == fence_char
                    && run >= fence_len
                    && trimmed[run..].trim().is_empty()
                {
                    in_fence = false;
                }
                continue;
            }
        }
        if in_fence {
            continue;
        }
        let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
            let heading = trimmed[hashes + 1..].trim().trim_end_matches('#').trim();
            let kind = match hashes {
                1 => "h1",
                2 => "h2",
                3 => "h3",
                4 => "h4",
                5 => "h5",
                _ => "h6",
            };
            push_entry(out, idx + 1, kind, heading);
        }
    }
}

fn extract_json_top_level(text: &str, out: &mut Vec<OutlineEntry>) {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    let mut line_1 = 1usize;
    let bytes = text.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            line_1 += 1;
            i += 1;
            continue;
        }
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'{' | b'[' => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' => {
                depth = (depth - 1).max(0);
                i += 1;
            }
            b'"' if depth == 1 => {
                let key_line = line_1;
                let start = i + 1;
                let mut j = start;
                let mut esc = false;
                while j < bytes.len() {
                    let cb = bytes[j];
                    if esc {
                        esc = false;
                    } else if cb == b'\\' {
                        esc = true;
                    } else if cb == b'"' {
                        break;
                    }
                    j += 1;
                }
                let mut k = j + 1;
                while k < bytes.len() && matches!(bytes[k], b' ' | b'\t' | b'\r') {
                    k += 1;
                }
                if k < bytes.len() && bytes[k] == b':' {
                    if let Some(key) = text.get(start..j) {
                        push_entry(out, key_line, "key", key);
                    }
                    i = k + 1;
                    continue;
                }
                i = j + 1;
            }
            b'"' => {
                in_string = true;
                i += 1;
            }
            _ => i += 1,
        }
    }
}

fn extract_toml(text: &str, out: &mut Vec<OutlineEntry>) {
    for (idx, line) in text.lines().enumerate() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("[[")
            && let Some(name) = rest.strip_suffix("]]")
        {
            push_entry(out, idx + 1, "array", name);
        } else if let Some(rest) = t.strip_prefix('[')
            && let Some(name) = rest.strip_suffix(']')
        {
            push_entry(out, idx + 1, "table", name);
        }
    }
}

fn extract_yaml_top_level(text: &str, out: &mut Vec<OutlineEntry>) {
    for (idx, line) in text.lines().enumerate() {
        if line.starts_with(' ') || line.starts_with('\t') {
            continue;
        }
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with("---") || t.starts_with("...") {
            continue;
        }
        if let Some((key, _)) = t.split_once(':') {
            let key = key.trim().trim_matches('"').trim_matches('\'');
            push_entry(out, idx + 1, "key", key);
        }
    }
}

fn strip_rust_vis(s: &str) -> &str {
    let t = s.trim_start();
    if let Some(rest) = t.strip_prefix("pub(")
        && let Some((_, after)) = rest.split_once(')')
    {
        return after.trim_start();
    }
    t.strip_prefix("pub ").map(str::trim_start).unwrap_or(t)
}

fn extract_rust(text: &str, out: &mut Vec<OutlineEntry>) {
    for (idx, line) in text.lines().enumerate() {
        let t = strip_rust_vis(line);
        for (prefix, kind) in [
            ("async fn ", "fn"),
            ("const fn ", "fn"),
            ("unsafe fn ", "fn"),
            ("fn ", "fn"),
            ("struct ", "struct"),
            ("enum ", "enum"),
            ("trait ", "trait"),
            ("mod ", "mod"),
            ("type ", "type"),
            ("const ", "const"),
        ] {
            if let Some(rest) = t.strip_prefix(prefix) {
                let name = take_ident(rest);
                if !name.is_empty() {
                    push_entry(out, idx + 1, kind, name);
                }
                break;
            }
        }
        if let Some(rest) = t.strip_prefix("impl")
            && rest.starts_with([' ', '<'])
        {
            let head = rest.split('{').next().unwrap_or(rest).trim();
            push_entry(out, idx + 1, "impl", head);
        }
    }
}

fn extract_js_ts(text: &str, out: &mut Vec<OutlineEntry>) {
    for (idx, line) in text.lines().enumerate() {
        let mut t = line.trim_start();
        for mod_kw in ["export ", "default ", "async ", "declare "] {
            if let Some(rest) = t.strip_prefix(mod_kw) {
                t = rest.trim_start();
            }
        }
        for (prefix, kind) in [
            ("function ", "fn"),
            ("class ", "class"),
            ("interface ", "iface"),
            ("type ", "type"),
            ("enum ", "enum"),
        ] {
            if let Some(rest) = t.strip_prefix(prefix) {
                let name = take_ident(rest.trim_start_matches('*'));
                if !name.is_empty() {
                    push_entry(out, idx + 1, kind, name);
                }
                break;
            }
        }
    }
}

fn extract_python(text: &str, out: &mut Vec<OutlineEntry>) {
    for (idx, line) in text.lines().enumerate() {
        let t = line.trim_start();
        for (prefix, kind) in [
            ("async def ", "fn"),
            ("def ", "fn"),
            ("class ", "class"),
        ] {
            if let Some(rest) = t.strip_prefix(prefix) {
                let name = take_ident(rest);
                if !name.is_empty() {
                    push_entry(out, idx + 1, kind, name);
                }
                break;
            }
        }
    }
}

fn extract_go(text: &str, out: &mut Vec<OutlineEntry>) {
    for (idx, line) in text.lines().enumerate() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix("func ") {
            let label = if let Some(after_recv) = rest.strip_prefix('(')
                && let Some((recv, sig)) = after_recv.split_once(')')
            {
                let name = take_ident(sig);
                let recv_type = recv.split_whitespace().last().unwrap_or("");
                if !name.is_empty() && !recv_type.is_empty() {
                    format!("{recv_type}.{name}")
                } else {
                    name.to_string()
                }
            } else {
                take_ident(rest).to_string()
            };
            push_entry(out, idx + 1, "fn", &label);
        } else if let Some(rest) = t.strip_prefix("type ") {
            let name = take_ident(rest);
            let kind = if rest.contains("interface") {
                "iface"
            } else if rest.contains("struct") {
                "struct"
            } else {
                "type"
            };
            push_entry(out, idx + 1, kind, name);
        }
    }
}

fn extract_c_like(text: &str, out: &mut Vec<OutlineEntry>) {
    for (idx, line) in text.lines().enumerate() {
        let t = line.trim_start();
        for (prefix, kind) in [
            ("pub fn ", "fn"),
            ("fn ", "fn"),
            ("func ", "fn"),
            ("function ", "fn"),
            ("fun ", "fn"),
            ("class ", "class"),
            ("public class ", "class"),
            ("struct ", "struct"),
            ("enum ", "enum"),
            ("interface ", "iface"),
            ("protocol ", "proto"),
            ("namespace ", "ns"),
        ] {
            if let Some(rest) = t.strip_prefix(prefix) {
                let name = take_ident(rest);
                if !name.is_empty() {
                    push_entry(out, idx + 1, kind, name);
                }
                break;
            }
        }
    }
}

fn extract_lua(text: &str, out: &mut Vec<OutlineEntry>) {
    for (idx, line) in text.lines().enumerate() {
        let t = line.trim_start();
        let rest = t
            .strip_prefix("local function ")
            .or_else(|| t.strip_prefix("function "));
        if let Some(r) = rest {
            let name = r.split('(').next().unwrap_or("").trim();
            push_entry(out, idx + 1, "fn", name);
        }
    }
}

fn extract_ruby(text: &str, out: &mut Vec<OutlineEntry>) {
    for (idx, line) in text.lines().enumerate() {
        let t = line.trim_start();
        for (prefix, kind) in [
            ("def ", "fn"),
            ("class ", "class"),
            ("module ", "mod"),
        ] {
            if let Some(rest) = t.strip_prefix(prefix) {
                let name = rest.split(['(', '<', ' ']).next().unwrap_or("").trim();
                push_entry(out, idx + 1, kind, name);
                break;
            }
        }
    }
}

fn extract_shell(text: &str, out: &mut Vec<OutlineEntry>) {
    for (idx, line) in text.lines().enumerate() {
        let t = line.trim_start();
        if let Some(rest) = t
            .strip_prefix("function ")
            .or_else(|| t.strip_prefix("Function "))
        {
            let name = rest.split(['(', ' ', '{']).next().unwrap_or("").trim();
            push_entry(out, idx + 1, "fn", name);
        } else if let Some(name) = t.strip_suffix("() {").or_else(|| t.strip_suffix("(){")) {
            let ident = take_ident(name);
            if !ident.is_empty() {
                push_entry(out, idx + 1, "fn", ident);
            }
        }
    }
}

fn extract_generic_fallback(text: &str, out: &mut Vec<OutlineEntry>) {
    for (idx, line) in text.lines().enumerate() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') && t.len() > 2 && !t.contains(' ') {
            push_entry(out, idx + 1, "sec", &t[1..t.len() - 1]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_outline_skips_fenced_code_blocks() {
        let md = "# Title\n```sh\n# not a heading\n```\n## Section\n### Sub\n";
        let entries = extract_outline(md, LanguageId::Markdown);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].label, "Title");
        assert_eq!(entries[0].line, 1);
        assert_eq!(entries[1].label, "Section");
        assert_eq!(entries[1].line, 5);
        assert_eq!(entries[2].label, "Sub");
        assert_eq!(entries[2].line, 6);
    }

    #[test]
    fn json_outline_collects_only_top_level_keys() {
        let json = "{\n  \"name\": \"zpad\",\n  \"nested\": {\n    \"inner\": 1\n  },\n  \"ok\": true\n}";
        let entries = extract_outline(json, LanguageId::Json);
        let keys: Vec<(&str, usize)> = entries.iter().map(|e| (e.label.as_str(), e.line)).collect();
        assert_eq!(keys, vec![("name", 2), ("nested", 3), ("ok", 6)]);
    }

    #[test]
    fn rust_and_go_and_ts_outlines_extract_symbols() {
        let rs = "pub struct App {}\nimpl App {\n    pub fn run(&self) {}\n}\n";
        let rs_entries = extract_outline(rs, LanguageId::Rust);
        assert_eq!(rs_entries.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), vec!["App", "App", "run"]);

        let go = "type User struct{}\nfunc (u *User) Name() string {}\nfunc main() {}\n";
        let go_entries = extract_outline(go, LanguageId::Go);
        assert_eq!(go_entries.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), vec!["User", "*User.Name", "main"]);

        let tsx = "export interface Props {}\nexport function AuthShell() {}\n";
        let tsx_entries = extract_outline(tsx, LanguageId::Tsx);
        assert_eq!(tsx_entries.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), vec!["Props", "AuthShell"]);
    }
}
