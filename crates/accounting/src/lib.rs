//! Canonical accounting domain model and pure accounting invariants.
//! Strictly independent of spreadsheet ingestion, SQLite persistence, and Tally adapters.

pub mod gst;
pub mod invariants;
pub mod voucher;

pub use gst::{apply_voucher_round_off, gst_state_name, validate_gstin, RoundOffConfig};
pub use invariants::{check_voucher_invariants, AccountingInvariantViolation};
pub use voucher::*;
