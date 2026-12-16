use common::{SourceRowId, ValidationIssueId, VoucherId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ResolutionStatus {
    #[default]
    Open,
    Resolved,
    AcknowledgedWarning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub id: ValidationIssueId,
    pub code: String,
    pub severity: Severity,
    pub message: String,
    pub rule_id: String,
    pub rule_version: String,
    pub voucher_id: Option<VoucherId>,
    pub source_row_id: Option<SourceRowId>,
    pub cell_ref: Option<String>,
    pub field_path: String,
    pub suggested_action: Option<String>,
    pub resolution_status: ResolutionStatus,
}

impl ValidationIssue {
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        code: impl Into<String>,
        severity: Severity,
        message: impl Into<String>,
        rule_id: impl Into<String>,
        rule_version: impl Into<String>,
        voucher_id: Option<VoucherId>,
        source_row_id: Option<SourceRowId>,
        cell_ref: Option<String>,
        field_path: impl Into<String>,
        suggested_action: Option<String>,
    ) -> Self {
        Self {
            id: ValidationIssueId::new(),
            code: code.into(),
            severity,
            message: message.into(),
            rule_id: rule_id.into(),
            rule_version: rule_version.into(),
            voucher_id,
            source_row_id,
            cell_ref,
            field_path: field_path.into(),
            suggested_action,
            resolution_status: ResolutionStatus::Open,
        }
    }

    #[must_use]
    pub fn is_blocking(&self) -> bool {
        self.severity == Severity::Error && self.resolution_status == ResolutionStatus::Open
    }
}
