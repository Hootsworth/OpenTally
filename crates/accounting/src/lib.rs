//! Canonical accounting domain model and pure accounting invariants.
//! Strictly independent of spreadsheet ingestion, SQLite persistence, and Tally adapters.

pub mod invariants;
pub mod voucher;

pub use invariants::{check_voucher_invariants, AccountingInvariantViolation};
pub use voucher::*;
