//! Shared domain primitives, typed identifiers, decimal-safe money, errors, and log redaction.

pub mod error;
pub mod ids;
pub mod money;
pub mod redact;

pub use error::{AppError, ErrorCategory, Result};
pub use ids::*;
pub use money::{CurrencyCode, Money, RoundingPolicy};
pub use redact::Redacted;
