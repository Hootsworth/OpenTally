//! Backend-enforced batch lifecycle state machine and explicit approval gate.

use common::{AppError, Result};
use serde::{Deserialize, Serialize};
use validation::ValidationReport;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BatchState {
    Draft,
    Processing,
    NeedsReview,
    Ready,
    Approved,
    Exported,
    Posting,
    PartiallyPosted,
    OutcomeUncertain,
    ReconciliationRequired,
    Posted,
    Failed,
}

impl BatchState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "Draft",
            Self::Processing => "Processing",
            Self::NeedsReview => "NeedsReview",
            Self::Ready => "Ready",
            Self::Approved => "Approved",
            Self::Exported => "Exported",
            Self::Posting => "Posting",
            Self::PartiallyPosted => "PartiallyPosted",
            Self::OutcomeUncertain => "OutcomeUncertain",
            Self::ReconciliationRequired => "ReconciliationRequired",
            Self::Posted => "Posted",
            Self::Failed => "Failed",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim() {
            "Draft" => Ok(Self::Draft),
            "Processing" => Ok(Self::Processing),
            "NeedsReview" => Ok(Self::NeedsReview),
            "Ready" => Ok(Self::Ready),
            "Approved" => Ok(Self::Approved),
            "Exported" => Ok(Self::Exported),
            "Posting" => Ok(Self::Posting),
            "PartiallyPosted" => Ok(Self::PartiallyPosted),
            "OutcomeUncertain" => Ok(Self::OutcomeUncertain),
            "ReconciliationRequired" => Ok(Self::ReconciliationRequired),
            "Posted" => Ok(Self::Posted),
            "Failed" => Ok(Self::Failed),
            other => Err(AppError::batch_state(
                "ERR_UNKNOWN_BATCH_STATE",
                format!("Unknown batch state '{other}'"),
            )),
        }
    }

    /// Valid transitions per ARCHITECTURE.md §11.
    #[must_use]
    pub const fn can_transition_to(self, target: Self) -> bool {
        matches!(
            (self, target),
            (Self::Draft, Self::Processing)
                | (Self::Processing, Self::NeedsReview)
                | (Self::Processing, Self::Failed)
                | (Self::NeedsReview, Self::Ready)
                | (Self::NeedsReview, Self::Draft)
                | (Self::Ready, Self::Approved)
                | (Self::Ready, Self::NeedsReview)
                | (Self::Approved, Self::Exported)
                | (Self::Approved, Self::Posting)
                | (Self::Posting, Self::PartiallyPosted)
                | (Self::Posting, Self::OutcomeUncertain)
                | (Self::Posting, Self::Posted)
                | (Self::Posting, Self::Failed)
                | (Self::PartiallyPosted, Self::Posting)
                | (Self::PartiallyPosted, Self::OutcomeUncertain)
                | (Self::OutcomeUncertain, Self::ReconciliationRequired)
                | (Self::ReconciliationRequired, Self::Posted)
                | (Self::ReconciliationRequired, Self::PartiallyPosted)
                | (Self::ReconciliationRequired, Self::Failed)
        )
    }

    pub fn transition_to(self, target: Self) -> Result<Self> {
        if self.can_transition_to(target) {
            Ok(target)
        } else {
            Err(AppError::batch_state(
                "ERR_INVALID_BATCH_TRANSITION",
                format!(
                    "Illegal batch state transition: {} -> {}",
                    self.as_str(),
                    target.as_str()
                ),
            ))
        }
    }
}

/// Validates that a batch is eligible for explicit human approval (`Ready -> Approved`).
pub fn verify_approval_eligibility(
    current_state: BatchState,
    report: &ValidationReport,
    warnings_acknowledged: bool,
) -> Result<()> {
    if current_state != BatchState::Ready {
        return Err(AppError::batch_state(
            "ERR_APPROVAL_REQUIRES_READY",
            format!(
                "Batch must be in Ready state before approval (current: {})",
                current_state.as_str()
            ),
        ));
    }
    if report.open_blocking_errors > 0 {
        return Err(AppError::validation(
            "ERR_APPROVAL_BLOCKING_ERRORS",
            format!(
                "Cannot approve batch: {} open blocking validation error(s) remain",
                report.open_blocking_errors
            ),
        ));
    }
    if report.open_warnings > 0 && !warnings_acknowledged {
        return Err(AppError::validation(
            "ERR_APPROVAL_WARNINGS_UNACKED",
            format!(
                "Cannot approve batch: {} warning(s) require explicit acknowledgement",
                report.open_warnings
            ),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_skipping_approval_or_forcing_posted() {
        assert_eq!(
            BatchState::Draft
                .transition_to(BatchState::Approved)
                .unwrap_err()
                .code(),
            "ERR_INVALID_BATCH_TRANSITION"
        );
        assert_eq!(
            BatchState::Ready
                .transition_to(BatchState::Posted)
                .unwrap_err()
                .code(),
            "ERR_INVALID_BATCH_TRANSITION"
        );
        assert_eq!(
            BatchState::OutcomeUncertain
                .transition_to(BatchState::Posted)
                .unwrap_err()
                .code(),
            "ERR_INVALID_BATCH_TRANSITION"
        );
        let ok = BatchState::OutcomeUncertain
            .transition_to(BatchState::ReconciliationRequired)
            .unwrap()
            .transition_to(BatchState::Posted)
            .unwrap();
        assert_eq!(ok, BatchState::Posted);
    }
}
