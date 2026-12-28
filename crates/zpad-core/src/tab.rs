use crate::{FileEncoding, FileEol, LanguageId};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TabId(pub Uuid);

impl TabId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for TabId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for TabId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewMode {
    #[default]
    Raw,
    Preview,
}

impl ViewMode {
    pub const fn toggle(self) -> Self {
        match self {
            Self::Raw => Self::Preview,
            Self::Preview => Self::Raw,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Raw => "Raw",
            Self::Preview => "Preview",
        }
    }
}

/// Where a file-backed tab stands relative to its file on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    InSync,
    LocalOnly,
    Stale,
    Conflict,
    Unknown,
}

/// Compute freshness from derived dirtiness + exact mtime equality (no clock skew tolerance).
pub fn compute_freshness(
    is_dirty: bool,
    synced_mtime: Option<u64>,
    observed_mtime: Option<u64>,
) -> Freshness {
    match (synced_mtime, observed_mtime) {
        (Some(synced), Some(observed)) => {
            let stale = observed != synced;
            match (is_dirty, stale) {
                (false, false) => Freshness::InSync,
                (true, false) => Freshness::LocalOnly,
                (false, true) => Freshness::Stale,
                (true, true) => Freshness::Conflict,
            }
        }
        _ => Freshness::Unknown,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabMeta {
    pub id: TabId,
    pub title: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default = "default_true")]
    pub open: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed_at: Option<u64>,
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub view_mode: ViewMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<LanguageId>,
    // File-backed fields (None = internal note)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_encoding: Option<FileEncoding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_eol: Option<FileEol>,
    #[serde(default)]
    pub is_dirty: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synced_mtime: Option<u64>,
    #[serde(default)]
    pub decoded_lossy: bool,
}

fn default_true() -> bool {
    true
}

impl TabMeta {
    pub fn new_internal(now_ms: u64) -> Self {
        Self {
            id: TabId::new(),
            title: None,
            pinned: false,
            open: true,
            closed_at: None,
            created_at: now_ms,
            updated_at: now_ms,
            tags: Vec::new(),
            view_mode: ViewMode::Raw,
            language: Some(LanguageId::Markdown),
            file_path: None,
            file_encoding: None,
            file_eol: None,
            is_dirty: false,
            synced_mtime: None,
            decoded_lossy: false,
        }
    }

    pub fn new_file_backed(
        path: PathBuf,
        encoding: FileEncoding,
        eol: FileEol,
        lossy: bool,
        mtime: Option<u64>,
        now_ms: u64,
    ) -> Self {
        let language = LanguageId::from_path(&path);
        Self {
            id: TabId::new(),
            title: None,
            pinned: false,
            open: true,
            closed_at: None,
            created_at: now_ms,
            updated_at: now_ms,
            tags: Vec::new(),
            view_mode: ViewMode::Raw,
            language: Some(language),
            file_path: Some(path),
            file_encoding: Some(encoding),
            file_eol: Some(eol),
            is_dirty: false,
            synced_mtime: mtime,
            decoded_lossy: lossy,
        }
    }

    pub fn is_file_backed(&self) -> bool {
        self.file_path.is_some()
    }

    pub fn effective_language(&self) -> LanguageId {
        if let Some(lang) = self.language {
            return lang;
        }
        match &self.file_path {
            Some(path) => LanguageId::from_path(path),
            None => LanguageId::Markdown,
        }
    }

    pub fn can_preview(&self) -> bool {
        self.effective_language().supports_preview()
    }

    pub fn can_save_in_place(&self) -> bool {
        self.is_file_backed()
            && !self.decoded_lossy
            && self.file_encoding.is_some()
            && self.file_eol.is_some()
    }
}

/// Full in-memory tab record pairing persisted metadata with live/pristine text.
#[derive(Debug, Clone)]
pub struct Tab {
    pub meta: TabMeta,
    pub content: String,
    pub pristine_content: Option<String>,
    pub conflict: bool,
}

impl Tab {
    pub fn display_title(&self) -> String {
        if let Some(title) = self.meta.title.as_deref().map(str::trim)
            && !title.is_empty()
        {
            return title.to_string();
        }
        if let Some(path) = &self.meta.file_path
            && let Some(name) = path.file_name().and_then(|n| n.to_str())
        {
            return name.to_string();
        }
        derive_title_from_content(&self.content).unwrap_or_else(|| "Untitled".to_string())
    }

    /// Recomputes `meta.is_dirty` for file-backed tabs against `pristine_content`.
    pub fn recompute_dirty(&mut self) -> bool {
        if self.meta.is_file_backed() {
            if let Some(pristine) = &self.pristine_content {
                self.meta.is_dirty = self.content != *pristine;
            }
        } else {
            self.meta.is_dirty = false;
        }
        self.meta.is_dirty
    }

    pub fn freshness(&self, observed_mtime: Option<u64>) -> Freshness {
        if !self.meta.is_file_backed() {
            return Freshness::InSync;
        }
        compute_freshness(self.meta.is_dirty, self.meta.synced_mtime, observed_mtime)
    }
}

pub fn derive_title_from_content(content: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim().trim_start_matches('#').trim();
        if !trimmed.is_empty() {
            let max_chars = 60;
            let mut out: String = trimmed.chars().take(max_chars).collect();
            if trimmed.chars().count() > max_chars {
                out.push('…');
            }
            return Some(out);
        }
    }
    None
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TabsIndex {
    #[serde(default)]
    pub tabs: Vec<TabMeta>,
    #[serde(default)]
    pub active_tab_id: Option<TabId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BinEntry {
    pub id: TabId,
    pub title: Option<String>,
    pub content: String,
    #[serde(default)]
    pub view_mode: ViewMode,
    #[serde(default)]
    pub tags: Vec<String>,
    pub removed_at: u64,
    pub original_created_at: u64,
}

impl BinEntry {
    pub fn display_title(&self) -> String {
        if let Some(t) = self.title.as_deref().map(str::trim)
            && !t.is_empty()
        {
            return t.to_string();
        }
        derive_title_from_content(&self.content).unwrap_or_else(|| "Untitled".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freshness_uses_exact_mtime_equality() {
        assert_eq!(compute_freshness(false, Some(1000), Some(1000)), Freshness::InSync);
        assert_eq!(compute_freshness(true, Some(1000), Some(1000)), Freshness::LocalOnly);
        assert_eq!(compute_freshness(false, Some(1000), Some(1001)), Freshness::Stale);
        assert_eq!(compute_freshness(true, Some(1000), Some(1001)), Freshness::Conflict);
        assert_eq!(compute_freshness(true, None, Some(1001)), Freshness::Unknown);
        assert_eq!(compute_freshness(false, Some(1000), None), Freshness::Unknown);
    }

    #[test]
    fn dirty_is_derived_and_reverts_cleanly() {
        let mut tab = Tab {
            meta: TabMeta::new_file_backed(
                PathBuf::from("a.txt"),
                FileEncoding::Utf8,
                FileEol::Lf,
                false,
                Some(50),
                100,
            ),
            content: "hello".into(),
            pristine_content: Some("hello".into()),
            conflict: false,
        };
        assert!(!tab.recompute_dirty());
        tab.content.push('!');
        assert!(tab.recompute_dirty());
        tab.content.pop();
        assert!(!tab.recompute_dirty());
    }

    #[test]
    fn encoding_and_eol_parse_strict_reject_unknown() {
        assert_eq!(FileEncoding::parse_strict("utf-8"), Some(FileEncoding::Utf8));
        assert_eq!(FileEncoding::parse_strict("ansi"), Some(FileEncoding::Windows1252));
        assert_eq!(FileEncoding::parse_strict("utf-32"), None);
        assert_eq!(FileEol::parse_strict("crlf"), Some(FileEol::Crlf));
        assert_eq!(FileEol::parse_strict("nel"), None);
    }

    #[test]
    fn title_derivation_strips_markdown_heading_prefix() {
        assert_eq!(
            derive_title_from_content("\n\n## My Great Note\nbody"),
            Some("My Great Note".into())
        );
        assert_eq!(derive_title_from_content("   \n\t"), None);
    }
}
