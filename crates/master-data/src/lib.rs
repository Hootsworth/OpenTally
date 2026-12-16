//! Master-data models, exact & advisory fuzzy matching, CSV import, and dependency ordering.
//! Ambiguous or fuzzy matches never silently merge or auto-create masters.

pub mod matcher;
pub mod model;
pub mod ordering;

pub use matcher::{import_masters_from_csv, match_master_name, FuzzyCandidate, MatchOutcome};
pub use model::{MasterEntity, MasterKind, MasterSource};
pub use ordering::sort_masters_for_import;
