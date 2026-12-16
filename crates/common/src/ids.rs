//! Stable internal UUIDv7 identifiers. Never use display names as primary keys.

use serde::{Deserialize, Serialize};
use std::fmt;
use uuid::Uuid;

macro_rules! define_id {
    ($name:ident, $doc:expr) => {
        #[doc = $doc]
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            /// Generates a new time-ordered UUIDv7 identifier.
            #[must_use]
            pub fn new() -> Self {
                Self(Uuid::now_v7())
            }

            /// Parses an identifier from its canonical hyphenated UUID string.
            pub fn parse(s: &str) -> Result<Self, uuid::Error> {
                Uuid::parse_str(s).map(Self)
            }

            /// Wraps an existing UUID.
            #[must_use]
            pub const fn from_uuid(uuid: Uuid) -> Self {
                Self(uuid)
            }

            /// Returns the inner UUID.
            #[must_use]
            pub const fn as_uuid(&self) -> &Uuid {
                &self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

define_id!(WorkspaceId, "Unique workspace identifier.");
define_id!(CompanyId, "Unique company profile identifier.");
define_id!(ConnectionId, "Unique Tally connection profile identifier.");
define_id!(SourceFileId, "Unique imported source file identifier.");
define_id!(WorksheetId, "Unique source worksheet identifier.");
define_id!(SourceRowId, "Unique source row identifier.");
define_id!(MappingTemplateId, "Unique mapping template identifier.");
define_id!(
    MappingVersionId,
    "Unique mapping template version identifier."
);
define_id!(ImportJobId, "Unique import job identifier.");
define_id!(VoucherId, "Unique canonical voucher identifier.");
define_id!(VoucherEntryId, "Unique canonical voucher entry identifier.");
define_id!(MasterId, "Unique accounting master identifier.");
define_id!(ValidationIssueId, "Unique validation issue identifier.");
define_id!(BatchId, "Unique batch identifier.");
define_id!(BatchItemId, "Unique batch item identifier.");
define_id!(PostingPlanId, "Unique persisted posting plan identifier.");
define_id!(PostingAttemptId, "Unique posting attempt identifier.");
define_id!(PostingChunkId, "Unique posting chunk identifier.");
define_id!(ReconciliationId, "Unique reconciliation result identifier.");
define_id!(AuditEventId, "Unique immutable audit event identifier.");
define_id!(ExportArtifactId, "Unique exported artifact identifier.");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_roundtrip_and_order() {
        let a = WorkspaceId::new();
        let b = WorkspaceId::new();
        let parsed = WorkspaceId::parse(&a.to_string()).expect("valid uuid");
        assert_eq!(a, parsed);
        assert!(a <= b);
    }
}
