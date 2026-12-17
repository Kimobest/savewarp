use std::path::PathBuf;
use thiserror::Error;

/// Unified error type for all SaveWarp vault operations.
#[derive(Debug, Error)]
pub enum SaveWarpError {
    #[error("save folder does not exist: {0}")]
    SavePathMissing(PathBuf),

    #[error("save folder is empty (no files to back up): {0}")]
    EmptySaveFolder(PathBuf),

    #[error("game profile not found: {0}")]
    GameNotFound(String),

    #[error("snapshot not found: {0}")]
    SnapshotNotFound(String),

    #[error("game '{0}' is already tracked")]
    DuplicateGame(String),

    #[error("zip archive error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, SaveWarpError>;
