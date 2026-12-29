pub mod encoding;
pub mod error;
pub mod fuzzy;
pub mod language;
pub mod settings;
pub mod tab;

pub use encoding::{FileEncoding, FileEol};
pub use error::{FileIoError, StorageError};
pub use fuzzy::{FuzzyMatch, fuzzy_match};
pub use language::LanguageId;
pub use settings::{KeymapConfig, Settings, ThemeMode, ThemePreset, WindowBounds};
pub use tab::{BinEntry, Freshness, Tab, TabId, TabMeta, TabsIndex, ViewMode, compute_freshness};
