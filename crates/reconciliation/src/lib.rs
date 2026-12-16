//! Posting plans, bounded chunking, response reconciliation, safe retry gating,
//! two-way diffs, cross-batch duplicate forensics, and explicit reversing-voucher workflows.

pub mod diff;
pub mod duplicates;

pub use diff::{
    compute_two_way_diff, DiffStatus, RemoteVoucherSnapshot, TwoWayDiffReport, VoucherDiffItem,
};
pub use duplicates::{
    analyze_cross_batch_duplicates, DuplicateForensicFinding, DuplicateForensicReport,
    DuplicateMatchKind, HistoricalVoucherRef,
};

use accounting::CanonicalVoucher;
use chrono::{NaiveDate, Utc};
use common::{
    AppError, BatchId, ConnectionId, Money, PostingChunkId, PostingPlanId, ReconciliationId, Result,
};
use master_data::MasterEntity;
use persistence::{PostingChunkRecord, PostingPlanRecord, ReconciliationRecord};
use serde::{Deserialize, Serialize};
use tally_adapter::{
    ImportResponseSummary, ResponseOutcomeKind, TallyAdapter, TallyReleaseProfile,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChunkStatus {
    Pending,
    InFlight,
    ConfirmedImported,
    ConfirmedRejected,
    PartiallyImported,
    IgnoredOrAltered,
    OutcomeUncertain,
    ManualVerificationRequired,
    ConnectFailed,
}

impl ChunkStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "Pending",
            Self::InFlight => "InFlight",
            Self::ConfirmedImported => "ConfirmedImported",
            Self::ConfirmedRejected => "ConfirmedRejected",
            Self::PartiallyImported => "PartiallyImported",
            Self::IgnoredOrAltered => "IgnoredOrAltered",
            Self::OutcomeUncertain => "OutcomeUncertain",
            Self::ManualVerificationRequired => "ManualVerificationRequired",
            Self::ConnectFailed => "ConnectFailed",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim() {
            "Pending" => Ok(Self::Pending),
            "InFlight" => Ok(Self::InFlight),
            "ConfirmedImported" => Ok(Self::ConfirmedImported),
            "ConfirmedRejected" => Ok(Self::ConfirmedRejected),
            "PartiallyImported" => Ok(Self::PartiallyImported),
            "IgnoredOrAltered" => Ok(Self::IgnoredOrAltered),
            "OutcomeUncertain" => Ok(Self::OutcomeUncertain),
            "ManualVerificationRequired" => Ok(Self::ManualVerificationRequired),
            "ConnectFailed" => Ok(Self::ConnectFailed),
            other => Err(AppError::reconciliation(
                "ERR_UNKNOWN_CHUNK_STATUS",
                format!("Unknown chunk status '{other}'"),
            )),
        }
    }

    /// Safe retry gate: ONLY pre-send ConnectFailed or clean ConfirmedRejected chunks may retry automatically.
    /// `OutcomeUncertain` and `ManualVerificationRequired` MUST be reconciled first!
    #[must_use]
    pub const fn can_safe_retry(self) -> bool {
        matches!(self, Self::ConfirmedRejected | Self::ConnectFailed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReconciliationOutcome {
    ConfirmedImported,
    ConfirmedRejected,
    PartiallyImported,
    IgnoredOrAltered,
    OutcomeUncertain,
    ManualVerificationRequired,
}

impl ReconciliationOutcome {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ConfirmedImported => "ConfirmedImported",
            Self::ConfirmedRejected => "ConfirmedRejected",
            Self::PartiallyImported => "PartiallyImported",
            Self::IgnoredOrAltered => "IgnoredOrAltered",
            Self::OutcomeUncertain => "OutcomeUncertain",
            Self::ManualVerificationRequired => "ManualVerificationRequired",
        }
    }
}

/// Builds and hashes bounded master & voucher posting chunks BEFORE any network transmission.
#[allow(clippy::too_many_arguments)]
pub fn build_posting_plan(
    batch_id: BatchId,
    connection_id: ConnectionId,
    company_name: &str,
    adapter: &dyn TallyAdapter,
    profile: TallyReleaseProfile,
    masters: &[MasterEntity],
    vouchers: &[CanonicalVoucher],
    chunk_size: usize,
) -> Result<(PostingPlanRecord, Vec<PostingChunkRecord>)> {
    let bounded_chunk = chunk_size.clamp(1, 500);
    let plan_id = PostingPlanId::new();
    let now = Utc::now().to_rfc3339();

    let mut expected_debit = vouchers
        .first()
        .map(|v| Money::zero(v.currency.clone()))
        .unwrap_or_else(|| Money::zero(Default::default()));
    let mut expected_credit = expected_debit.clone();
    for v in vouchers {
        expected_debit = expected_debit.checked_add(&v.total_debits()?)?;
        expected_credit = expected_credit.checked_add(&v.total_credits()?)?;
    }

    let mut chunks = Vec::new();
    let mut next_idx = 0usize;

    // 1. Masters chunk(s) precede dependent vouchers
    for m_slice in masters.chunks(bounded_chunk) {
        let payload = adapter.prepare_masters_payload(company_name, m_slice, profile)?;
        let item_ids: Vec<String> = m_slice.iter().map(|m| m.id.to_string()).collect();
        chunks.push(PostingChunkRecord {
            id: PostingChunkId::new(),
            posting_plan_id: plan_id,
            chunk_index: next_idx,
            chunk_kind: "Masters".to_owned(),
            item_ids_json: serde_json::to_string(&item_ids)
                .map_err(|e| AppError::internal("ERR_PLAN_JSON", e.to_string()))?,
            payload_sha256: payload.sha256,
            payload_text: payload.body,
            status: ChunkStatus::Pending.as_str().to_owned(),
            attempt_count: 0,
            updated_at: now.clone(),
        });
        next_idx += 1;
    }

    // 2. Bounded voucher chunks
    for v_slice in vouchers.chunks(bounded_chunk) {
        let payload = adapter.prepare_vouchers_payload(company_name, v_slice, profile)?;
        let item_ids: Vec<String> = v_slice.iter().map(|v| v.id.to_string()).collect();
        chunks.push(PostingChunkRecord {
            id: PostingChunkId::new(),
            posting_plan_id: plan_id,
            chunk_index: next_idx,
            chunk_kind: "Vouchers".to_owned(),
            item_ids_json: serde_json::to_string(&item_ids)
                .map_err(|e| AppError::internal("ERR_PLAN_JSON", e.to_string()))?,
            payload_sha256: payload.sha256,
            payload_text: payload.body,
            status: ChunkStatus::Pending.as_str().to_owned(),
            attempt_count: 0,
            updated_at: now.clone(),
        });
        next_idx += 1;
    }

    let plan = PostingPlanRecord {
        id: plan_id,
        batch_id,
        connection_id,
        adapter_kind: adapter.adapter_name().to_owned(),
        chunk_size: bounded_chunk,
        expected_voucher_count: vouchers.len(),
        expected_debit_total: expected_debit.to_canonical_string(),
        expected_credit_total: expected_credit.to_canonical_string(),
        created_at: now,
    };

    Ok((plan, chunks))
}

/// Evaluates an `ImportResponseSummary` against `expected_count` — never treats HTTP 200 alone as success.
#[must_use]
pub fn reconcile_chunk_response(
    batch_id: BatchId,
    chunk_id: PostingChunkId,
    expected_count: usize,
    summary: &ImportResponseSummary,
) -> (ChunkStatus, ReconciliationRecord) {
    let confirmed_new = summary.created;
    let altered_or_ignored = summary.altered + summary.ignored + summary.combined;
    let rejected = summary.errors + summary.exceptions;

    let (chunk_status, outcome) = match summary.outcome_kind {
        ResponseOutcomeKind::Uncertain => (
            ChunkStatus::OutcomeUncertain,
            ReconciliationOutcome::OutcomeUncertain,
        ),
        ResponseOutcomeKind::Clear => {
            if confirmed_new == expected_count && altered_or_ignored == 0 && rejected == 0 {
                (
                    ChunkStatus::ConfirmedImported,
                    ReconciliationOutcome::ConfirmedImported,
                )
            } else if altered_or_ignored > 0 && rejected == 0 {
                (
                    ChunkStatus::IgnoredOrAltered,
                    ReconciliationOutcome::IgnoredOrAltered,
                )
            } else {
                (
                    ChunkStatus::OutcomeUncertain,
                    ReconciliationOutcome::OutcomeUncertain,
                )
            }
        }
        ResponseOutcomeKind::PartialOrErrors => {
            if confirmed_new == 0 && altered_or_ignored == 0 {
                (
                    ChunkStatus::ConfirmedRejected,
                    ReconciliationOutcome::ConfirmedRejected,
                )
            } else if confirmed_new > 0 || altered_or_ignored > 0 {
                (
                    ChunkStatus::PartiallyImported,
                    ReconciliationOutcome::PartiallyImported,
                )
            } else {
                (
                    ChunkStatus::OutcomeUncertain,
                    ReconciliationOutcome::OutcomeUncertain,
                )
            }
        }
    };

    let record = ReconciliationRecord {
        id: ReconciliationId::new(),
        batch_id,
        chunk_id: Some(chunk_id),
        outcome: outcome.as_str().to_owned(),
        expected_count,
        confirmed_count: confirmed_new,
        rejected_count: rejected,
        ignored_or_altered_count: altered_or_ignored,
        details_json: serde_json::to_string(summary).unwrap_or_else(|_| "{}".to_owned()),
        verified_by: "system".to_owned(),
        verified_at: Utc::now().to_rfc3339(),
    };

    (chunk_status, record)
}

/// Builds an immutable manual verification record after operator checks Tally directly.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn build_manual_reconciliation(
    batch_id: BatchId,
    chunk_id: Option<PostingChunkId>,
    outcome: ReconciliationOutcome,
    expected_count: usize,
    confirmed_count: usize,
    rejected_count: usize,
    ignored_or_altered_count: usize,
    actor: &str,
    note: &str,
) -> ReconciliationRecord {
    ReconciliationRecord {
        id: ReconciliationId::new(),
        batch_id,
        chunk_id,
        outcome: outcome.as_str().to_owned(),
        expected_count,
        confirmed_count,
        rejected_count,
        ignored_or_altered_count,
        details_json: serde_json::json!({ "manual_note": note }).to_string(),
        verified_by: actor.to_owned(),
        verified_at: Utc::now().to_rfc3339(),
    }
}

/// Generates explicit reversing vouchers for posted vouchers (never deletes batch history).
#[must_use]
pub fn create_reversal_vouchers(
    posted_vouchers: &[CanonicalVoucher],
    reversal_date: NaiveDate,
    reference_prefix: &str,
) -> Vec<CanonicalVoucher> {
    posted_vouchers
        .iter()
        .enumerate()
        .map(|(i, v)| v.build_reversal(reversal_date, format!("{reference_prefix}-{}", i + 1)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uncertain_chunks_cannot_be_retried_blindly() {
        assert!(!ChunkStatus::OutcomeUncertain.can_safe_retry());
        assert!(!ChunkStatus::PartiallyImported.can_safe_retry());
        assert!(!ChunkStatus::ConfirmedImported.can_safe_retry());
        assert!(ChunkStatus::ConfirmedRejected.can_safe_retry());
        assert!(ChunkStatus::ConnectFailed.can_safe_retry());
    }

    #[test]
    fn http_200_with_uncertain_or_partial_xml_never_marks_confirmed_imported() {
        let bid = BatchId::new();
        let cid = PostingChunkId::new();

        let uncertain_summary = ImportResponseSummary {
            http_status: Some(200),
            outcome_kind: ResponseOutcomeKind::Uncertain,
            created: 0,
            altered: 0,
            deleted: 0,
            combined: 0,
            ignored: 0,
            errors: 0,
            cancelled: 0,
            exceptions: 0,
            last_vch_id: None,
            last_mid: None,
            line_errors: vec!["Truncated XML".to_owned()],
            raw_sha256: "abc".to_owned(),
            notes: "".to_owned(),
        };
        let (st, rec) = reconcile_chunk_response(bid, cid, 5, &uncertain_summary);
        assert_eq!(st, ChunkStatus::OutcomeUncertain);
        assert_eq!(rec.outcome, "OutcomeUncertain");
    }
}
