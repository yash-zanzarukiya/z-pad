use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum FileIoError {
    ReadFailed { path: PathBuf, reason: String },
    WriteFailed { path: PathBuf, reason: String },
    UnknownEncoding { label: String },
    UnknownEol { label: String },
}

impl std::fmt::Display for FileIoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ReadFailed { path, reason } => {
                write!(f, "failed to read '{}': {reason}", path.display())
            }
            Self::WriteFailed { path, reason } => {
                write!(f, "failed to write '{}': {reason}", path.display())
            }
            Self::UnknownEncoding { label } => {
                write!(f, "unknown encoding '{label}' — refusing to write")
            }
            Self::UnknownEol { label } => {
                write!(f, "unknown line ending '{label}' — refusing to write")
            }
        }
    }
}

impl std::error::Error for FileIoError {}

#[derive(Debug, Clone)]
pub enum StorageError {
    Io { path: PathBuf, reason: String },
    Serialize(String),
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io { path, reason } => {
                write!(f, "storage error at '{}': {reason}", path.display())
            }
            Self::Serialize(reason) => write!(f, "serialization error: {reason}"),
        }
    }
}

impl std::error::Error for StorageError {}
