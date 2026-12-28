use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum WinZError {
    #[error("configuration directory is unavailable")]
    ConfigDirUnavailable,
    #[error("I/O failure: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization failure: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("file watcher failure: {0}")]
    Watcher(#[from] notify::Error),
    #[error("platform failure: {0}")]
    Platform(String),
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    #[error("network failure: {0}")]
    Network(String),
    #[error("integrity check failed: {0}")]
    Integrity(String),
}

impl WinZError {
    pub fn detail(&self) -> String {
        match self {
            WinZError::Platform(text)
            | WinZError::InvalidArgument(text)
            | WinZError::Network(text)
            | WinZError::Integrity(text) => text.clone(),
            other => other.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SerializedError {
    code: &'static str,
    message: String,
}

impl Serialize for WinZError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let code = match self {
            WinZError::ConfigDirUnavailable => "CONFIG_DIR_UNAVAILABLE",
            WinZError::Io(_) => "IO_ERROR",
            WinZError::Serde(_) => "SERDE_ERROR",
            WinZError::Watcher(_) => "WATCHER_ERROR",
            WinZError::Platform(_) => "PLATFORM_ERROR",
            WinZError::InvalidArgument(_) => "INVALID_ARGUMENT",
            WinZError::Network(_) => "NETWORK_ERROR",
            WinZError::Integrity(_) => "INTEGRITY_ERROR",
        };
        let payload = SerializedError {
            code,
            message: self.detail(),
        };
        payload.serialize(serializer)
    }
}

pub type WinZResult<T> = Result<T, WinZError>;
