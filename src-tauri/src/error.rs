use serde::{Serialize, Serializer};
use thiserror::Error;

/// Unified application error returned by Tauri commands.
#[derive(Debug, Error)]
pub enum AppError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Protected system path cannot be modified: {0}")]
    ProtectedPath(String),

    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("Command failed: {0}")]
    CommandFailed(String),

    #[error("Backup not found: {0}")]
    BackupNotFound(String),

    #[error("Item not found: {0}")]
    NotFound(String),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            AppError::Io(_) => "IO_ERROR",
            AppError::ProtectedPath(_) => "PROTECTED_PATH",
            AppError::InvalidInput(_) => "INVALID_INPUT",
            AppError::CommandFailed(_) => "COMMAND_FAILED",
            AppError::BackupNotFound(_) => "BACKUP_NOT_FOUND",
            AppError::NotFound(_) => "NOT_FOUND",
            AppError::Serialization(_) => "SERIALIZATION_ERROR",
        }
    }
}

#[derive(Serialize)]
struct SerializedError<'a> {
    code: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    _marker: Option<&'a ()>,
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        SerializedError {
            code: self.code(),
            message: self.to_string(),
            _marker: None,
        }
        .serialize(serializer)
    }
}
