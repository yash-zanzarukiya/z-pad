pub mod app_store;
pub mod atomic;
pub mod file_ops;

pub use app_store::{
    AppStore, DISCARDED_EXPIRY_DAYS, LoadedTabsIndex, SettingsStore, now_ms,
};
pub use atomic::atomic_write;
pub use file_ops::{
    FileOpenResult, FileWriteResult, MAX_OPEN_FILE_BYTES, apply_eol, decode_bytes, detect_eol,
    encode_body, file_mtime_ms, is_probably_binary, normalize_to_lf, read_file_encoded,
    write_file_encoded,
};
