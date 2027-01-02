use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;

/// Supported syntax highlighting languages.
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
    Tsx,
    Html,
    Css,
    Astro,
    Svelte,
    Rust,
    Python,
    Go,
    C,
    Cpp,
    CSharp,
    Java,
    Kotlin,
    Swift,
    Zig,
    Lua,
    Php,
    Ruby,
    Shell,
    PowerShell,
    Sql,
    GraphQL,
    Proto,
    CMake,
    Make,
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
        Self::Tsx,
        Self::Html,
        Self::Css,
        Self::Astro,
        Self::Svelte,
        Self::Rust,
        Self::Python,
        Self::Go,
        Self::C,
        Self::Cpp,
        Self::CSharp,
        Self::Java,
        Self::Kotlin,
        Self::Swift,
        Self::Zig,
        Self::Lua,
        Self::Php,
        Self::Ruby,
        Self::Shell,
        Self::PowerShell,
        Self::Sql,
        Self::GraphQL,
        Self::Proto,
        Self::CMake,
        Self::Make,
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
            Self::Tsx => "TSX / JSX",
            Self::Html => "HTML",
            Self::Css => "CSS",
            Self::Astro => "Astro",
            Self::Svelte => "Svelte",
            Self::Rust => "Rust",
            Self::Python => "Python",
            Self::Go => "Go",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::CSharp => "C#",
            Self::Java => "Java",
            Self::Kotlin => "Kotlin",
            Self::Swift => "Swift",
            Self::Zig => "Zig",
            Self::Lua => "Lua",
            Self::Php => "PHP",
            Self::Ruby => "Ruby",
            Self::Shell => "Shell",
            Self::PowerShell => "PowerShell",
            Self::Sql => "SQL",
            Self::GraphQL => "GraphQL",
            Self::Proto => "Protobuf",
            Self::CMake => "CMake",
            Self::Make => "Make",
            Self::Diff => "Diff",
        }
    }

    pub const fn line_comment(self) -> Option<&'static str> {
        match self {
            Self::Rust
            | Self::JavaScript
            | Self::TypeScript
            | Self::Tsx
            | Self::Css
            | Self::Go
            | Self::C
            | Self::Cpp
            | Self::CSharp
            | Self::Java
            | Self::Kotlin
            | Self::Swift
            | Self::Zig
            | Self::Php
            | Self::Proto => Some("//"),
            Self::Python
            | Self::Ruby
            | Self::Shell
            | Self::PowerShell
            | Self::Toml
            | Self::Yaml
            | Self::GraphQL
            | Self::CMake
            | Self::Make => Some("#"),
            Self::Sql | Self::Lua => Some("--"),
            Self::PlainText
            | Self::Markdown
            | Self::Json
            | Self::Html
            | Self::Astro
            | Self::Svelte
            | Self::Diff => None,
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
        if name == "cmakelists.txt" {
            return Self::CMake;
        }
        if name == "makefile" || name == "gnumakefile" {
            return Self::Make;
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
            "js" | "mjs" | "cjs" => Self::JavaScript,
            "ts" | "mts" | "cts" => Self::TypeScript,
            "tsx" | "jsx" => Self::Tsx,
            "html" | "htm" | "xml" | "svg" => Self::Html,
            "css" | "scss" => Self::Css,
            "astro" => Self::Astro,
            "svelte" => Self::Svelte,
            "rs" => Self::Rust,
            "py" | "pyi" => Self::Python,
            "go" => Self::Go,
            "c" | "h" => Self::C,
            "cc" | "cpp" | "cxx" | "hh" | "hpp" | "hxx" => Self::Cpp,
            "cs" => Self::CSharp,
            "java" => Self::Java,
            "kt" | "kts" | "ktm" => Self::Kotlin,
            "swift" => Self::Swift,
            "zig" => Self::Zig,
            "lua" => Self::Lua,
            "php" | "phtml" => Self::Php,
            "rb" => Self::Ruby,
            "sh" | "bash" | "zsh" | "fish" => Self::Shell,
            "ps1" | "psm1" | "psd1" => Self::PowerShell,
            "sql" => Self::Sql,
            "graphql" | "gql" => Self::GraphQL,
            "proto" => Self::Proto,
            "cmake" => Self::CMake,
            "mk" | "make" => Self::Make,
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
            "js" | "javascript" | "mjs" | "cjs" => Self::JavaScript,
            "ts" | "typescript" | "mts" | "cts" => Self::TypeScript,
            "tsx" | "jsx" => Self::Tsx,
            "html" | "htm" | "xml" | "svg" => Self::Html,
            "css" | "scss" => Self::Css,
            "astro" => Self::Astro,
            "svelte" => Self::Svelte,
            "rs" | "rust" => Self::Rust,
            "py" | "python" => Self::Python,
            "go" | "golang" => Self::Go,
            "c" => Self::C,
            "cpp" | "c++" | "cc" | "cxx" => Self::Cpp,
            "cs" | "csharp" => Self::CSharp,
            "java" => Self::Java,
            "kt" | "kts" | "kotlin" => Self::Kotlin,
            "swift" => Self::Swift,
            "zig" => Self::Zig,
            "lua" => Self::Lua,
            "php" => Self::Php,
            "rb" | "ruby" => Self::Ruby,
            "sh" | "bash" | "zsh" | "shell" | "console" => Self::Shell,
            "ps1" | "powershell" | "pwsh" => Self::PowerShell,
            "sql" => Self::Sql,
            "graphql" | "gql" => Self::GraphQL,
            "proto" | "protobuf" => Self::Proto,
            "cmake" => Self::CMake,
            "make" | "makefile" => Self::Make,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_path_distinguishes_tsx_jsx_and_new_grammars() {
        assert_eq!(LanguageId::from_path(Path::new("AuthShell.tsx")), LanguageId::Tsx);
        assert_eq!(LanguageId::from_path(Path::new("App.jsx")), LanguageId::Tsx);
        assert_eq!(LanguageId::from_path(Path::new("index.ts")), LanguageId::TypeScript);
        assert_eq!(LanguageId::from_path(Path::new("index.js")), LanguageId::JavaScript);
        assert_eq!(LanguageId::from_path(Path::new("main.go")), LanguageId::Go);
        assert_eq!(LanguageId::from_path(Path::new("main.cpp")), LanguageId::Cpp);
        assert_eq!(LanguageId::from_path(Path::new("CMakeLists.txt")), LanguageId::CMake);
        assert_eq!(LanguageId::from_path(Path::new("Makefile")), LanguageId::Make);
        assert_eq!(LanguageId::from_path(Path::new("Page.astro")), LanguageId::Astro);
        assert_eq!(LanguageId::from_path(Path::new("Card.svelte")), LanguageId::Svelte);
        assert_eq!(LanguageId::from_path(Path::new("build.zig")), LanguageId::Zig);
    }
}
