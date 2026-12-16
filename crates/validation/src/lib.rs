//! Pure, reproducible accounting and Tally-compatibility validation rules engine.
//! Never mutates source records; balanced vouchers are not assumed valid on balance alone.

pub mod engine;
pub mod issue;
pub mod rules;

pub use engine::{
    validate_vouchers, HistoricalVoucherFingerprint, ValidationContext, ValidationReport,
};
pub use issue::{ResolutionStatus, Severity, ValidationIssue};
