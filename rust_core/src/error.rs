use crate::pairing::PairingError;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("storage error: {0}")]
    Storage(#[from] rusqlite::Error),
    #[error("stored data cannot be decrypted")]
    Sealed,
    #[error("key store error: {0}")]
    KeyStore(String),
    #[error("system random generator failed")]
    Random,
    #[error("clipboard error: {0}")]
    Clipboard(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("secure channel failed")]
    Channel,
    #[error("connection closed")]
    Closed,
    #[error("timed out")]
    Timeout,
    #[error(transparent)]
    Pairing(#[from] PairingError),
    #[error("item exceeds the size limit")]
    TooLarge,
    #[error("invalid input: {0}")]
    Invalid(&'static str),
    #[error("not found")]
    NotFound,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl From<snow::Error> for Error {
    fn from(_: snow::Error) -> Self {
        Self::Channel
    }
}

impl From<tokio::time::error::Elapsed> for Error {
    fn from(_: tokio::time::error::Elapsed) -> Self {
        Self::Timeout
    }
}

impl From<getrandom::Error> for Error {
    fn from(_: getrandom::Error) -> Self {
        Self::Random
    }
}
