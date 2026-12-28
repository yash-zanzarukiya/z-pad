use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;

/// Supported syntax highlighting languages (compiled into `zpad-buffer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LanguageId {
    #[default]
    PlainText,
    Markdown,
    Json,
    Toml,
    Yaml,
    JavaScript,
    TypeScript,
    Html,
    Css,
    Rust,
    Python,
    Shell,
    PowerShell,
    Sql,
    Diff,
}

impl LanguageId {
    pub const ALL: &'static [Self] = &[
        Self::PlainText,
        Self::Markdown,
        Self::Json,
        Self::Toml,
        Self::Yaml,
        Self::JavaScript,
        Self::TypeScript,
        Self::Html,
        Self::Css,
        Self::Rust,
        Self::Python,
        Self::Shell,
        Self::PowerShell,
        Self::Sql,
        Self::Diff,
    ];

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::PlainText => "Plain Text",
            Self::Markdown => "Markdown",
            Self::Json => "JSON",
            Self::Toml => "TOML",
            Self::Yaml => "YAML",
            Self::JavaScript => "JavaScript",
            Self::TypeScript => "TypeScript",
            Self::Html => "HTML",
            Self::Css => "CSS",
            Self::Rust => "Rust",
            Self::Python => "Python",
            Self::Shell => "Shell",
            Self::PowerShell => "PowerShell",
            Self::Sql => "SQL",
            Self::Diff => "Diff",
        }
    }

    pub const fn line_comment(self) -> Option<&'static str> {
        match self {
            Self::Rust | Self::JavaScript | Self::TypeScript | Self::Css => Some("//"),
            Self::Python | Self::Shell | Self::PowerShell | Self::Toml | Self::Yaml => Some("#"),
            Self::Sql => Some("--"),
            Self::PlainText | Self::Markdown | Self::Json | Self::Html | Self::Diff => None,
        }
    }

    pub const fn supports_preview(self) -> bool {
        matches!(self, Self::Markdown)
    }

    pub fn from_path(path: &Path) -> Self {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if name == "cargo.lock" || name == "cargo.toml" || name.ends_with(".toml") {
            return Self::Toml;
        }
        if name == ".env" || name.starts_with(".env.") || name == "dockerfile" {
            return Self::Shell;
        }

        match path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "md" | "markdown" | "mdx" => Self::Markdown,
            "json" | "jsonc" => Self::Json,
            "toml" => Self::Toml,
            "yaml" | "yml" => Self::Yaml,
            "js" | "mjs" | "cjs" | "jsx" => Self::JavaScript,
            "ts" | "mts" | "cts" | "tsx" => Self::TypeScript,
            "html" | "htm" | "xml" | "svg" => Self::Html,
            "css" | "scss" => Self::Css,
            "rs" => Self::Rust,
            "py" | "pyi" => Self::Python,
            "sh" | "bash" | "zsh" | "fish" => Self::Shell,
            "ps1" | "psm1" | "psd1" => Self::PowerShell,
            "sql" => Self::Sql,
            "diff" | "patch" => Self::Diff,
            _ => Self::PlainText,
        }
    }

    pub fn from_fence_info(info: &str) -> Self {
        let token = info
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match token.as_str() {
            "md" | "markdown" => Self::Markdown,
            "json" | "jsonc" => Self::Json,
            "toml" => Self::Toml,
            "yaml" | "yml" => Self::Yaml,
            "js" | "javascript" | "jsx" | "mjs" | "cjs" => Self::JavaScript,
            "ts" | "typescript" | "tsx" | "mts" | "cts" => Self::TypeScript,
            "html" | "htm" | "xml" | "svg" => Self::Html,
            "css" | "scss" => Self::Css,
            "rs" | "rust" => Self::Rust,
            "py" | "python" => Self::Python,
            "sh" | "bash" | "zsh" | "shell" | "console" => Self::Shell,
            "ps1" | "powershell" | "pwsh" => Self::PowerShell,
            "sql" => Self::Sql,
            "diff" | "patch" => Self::Diff,
            _ => Self::PlainText,
        }
    }
}

impl fmt::Display for LanguageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}
