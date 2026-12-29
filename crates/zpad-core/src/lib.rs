pub mod encoding;
pub mod error;
pub mod fuzzy;
pub mod language;
pub mod settings;
pub mod tab;
pub mod updater;

pub use encoding::{FileEncoding, FileEol};
pub use error::{FileIoError, StorageError};
pub use fuzzy::{FuzzyMatch, fuzzy_match};
pub use language::LanguageId;
pub use settings::{KeymapConfig, Settings, ThemeMode, ThemePreset, WindowBounds};
pub use tab::{BinEntry, Freshness, Tab, TabId, TabMeta, TabsIndex, ViewMode, compute_freshness};
pub use updater::{
    CHECKSUMS_ASSET_NAME, GITHUB_REPO, RELEASES_LATEST_API, UpdateInfo, is_newer_version,
    parse_latest_release, parse_semver, parse_sha256_for_asset,
};
