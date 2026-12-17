use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("{0}")]
    NotFound(String),
    #[error("unsafe path rejected: {0}")]
    UnsafePath(String),
    #[error("backup integrity check failed: {0}")]
    Integrity(String),
    #[error("{0}")]
    Invalid(String),
    #[error("some files are locked by another program (is the game or a mod manager running?): {0}")]
    Locked(String),
    #[error("not enough free disk space: need about {needed} bytes, {available} available")]
    DiskSpace { needed: u64, available: u64 },
    #[error("operation cancelled")]
    Cancelled,
    #[error("the game appears to be running ({0}); close it before restoring")]
    GameRunning(String),
}

pub type Result<T> = std::result::Result<T, Error>;

pub trait IoContext<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T>;
}

impl<T> IoContext<T> for std::io::Result<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T> {
        self.map_err(|source| Error::Io { path: path.into(), source })
    }
}
