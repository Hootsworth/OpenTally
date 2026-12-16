//! Structured application errors with stable error codes and safe user messages.

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCategory {
    Validation,
    Accounting,
    Ingestion,
    Mapping,
    Persistence,
    Security,
    BatchState,
    TallyAdapter,
    Reconciliation,
    UnsupportedCapability,
    NotFound,
    Cancelled,
    Internal,
}

#[derive(Debug, Error, Clone, Serialize, Deserialize)]
#[error("[{code}] {message}")]
pub struct AppError {
    code: String,
    category: ErrorCategory,
    message: String,
}

impl AppError {
    #[must_use]
    pub fn new(
        category: ErrorCategory,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            category,
            message: message.into(),
        }
    }

    #[must_use]
    pub fn validation(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::Validation, code, message)
    }

    #[must_use]
    pub fn accounting(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::Accounting, code, message)
    }

    #[must_use]
    pub fn ingestion(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::Ingestion, code, message)
    }

    #[must_use]
    pub fn mapping(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::Mapping, code, message)
    }

    #[must_use]
    pub fn persistence(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::Persistence, code, message)
    }

    #[must_use]
    pub fn security(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::Security, code, message)
    }

    #[must_use]
    pub fn batch_state(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::BatchState, code, message)
    }

    #[must_use]
    pub fn tally_adapter(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::TallyAdapter, code, message)
    }

    #[must_use]
    pub fn reconciliation(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::Reconciliation, code, message)
    }

    #[must_use]
    pub fn unsupported(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::UnsupportedCapability, code, message)
    }

    #[must_use]
    pub fn not_found(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::NotFound, code, message)
    }

    #[must_use]
    pub fn cancelled(message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::Cancelled, "ERR_CANCELLED", message)
    }

    #[must_use]
    pub fn internal(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::Internal, code, message)
    }

    #[must_use]
    pub fn code(&self) -> &str {
        &self.code
    }

    #[must_use]
    pub const fn category(&self) -> ErrorCategory {
        self.category
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}
