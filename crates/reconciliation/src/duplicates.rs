//! Cross-batch duplicate forensics detecting exact voucher numbers, composite key matches,
//! and near-duplicate fuzzy matches across previously stored batches for the same company.

use accounting::CanonicalVoucher;
use chrono::NaiveDate;
use common::{BatchId, VoucherId};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use strsim::jaro_winkler;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoricalVoucherRef {
    pub voucher_id: VoucherId,
    pub batch_id: Option<BatchId>,
    pub batch_name: Option<String>,
    pub voucher_type: String,
    pub voucher_number: String,
    pub voucher_date: NaiveDate,
    pub party_ledger_name: Option<String>,
    #[serde(with = "rust_decimal::serde::str")]
    pub amount: Decimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DuplicateMatchKind {
    ExactVoucherNumber,
    CompositeDatePartyAmount,
    FuzzyNearDuplicate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuplicateForensicFinding {
    pub candidate_voucher_id: VoucherId,
    pub candidate_voucher_number: String,
    pub candidate_voucher_type: String,
    pub candidate_date: NaiveDate,
    pub matched_voucher_id: VoucherId,
    pub matched_batch_id: Option<BatchId>,
    pub matched_batch_name: Option<String>,
    pub matched_voucher_number: String,
    pub matched_date: NaiveDate,
    pub match_kind: DuplicateMatchKind,
    pub confidence_bps: u16,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuplicateForensicReport {
    pub scanned_candidates: usize,
    pub scanned_historical: usize,
    pub exact_count: usize,
    pub composite_count: usize,
    pub fuzzy_count: usize,
    pub findings: Vec<DuplicateForensicFinding>,
}

fn norm(s: &str) -> String {
    s.trim().to_ascii_lowercase()
}

fn candidate_gross_amount(v: &CanonicalVoucher) -> Decimal {
    let dr = v
        .total_debits()
        .map(|m| m.amount())
        .unwrap_or(Decimal::ZERO);
    let cr = v
        .total_credits()
        .map(|m| m.amount())
        .unwrap_or(Decimal::ZERO);
    dr.max(cr)
}

/// Scans `candidates` against `historical` vouchers in prior batches of the same company.
#[must_use]
pub fn analyze_cross_batch_duplicates(
    candidates: &[CanonicalVoucher],
    historical: &[HistoricalVoucherRef],
) -> DuplicateForensicReport {
    let mut findings = Vec::new();
    let mut exact_count = 0usize;
    let mut composite_count = 0usize;
    let mut fuzzy_count = 0usize;

    for v in candidates {
        let v_type = norm(v.voucher_type.as_str());
        let v_num = norm(&v.voucher_number);
        let v_party = norm(
            v.party_ledger
                .as_ref()
                .map(|p| p.ledger_name.as_str())
                .unwrap_or(""),
        );
        let v_amt = candidate_gross_amount(v);

        for h in historical {
            if h.voucher_id == v.id || norm(&h.voucher_type) != v_type {
                continue;
            }
            let h_num = norm(&h.voucher_number);
            let h_party = norm(h.party_ledger_name.as_deref().unwrap_or(""));

            if !v_num.is_empty() && v_num == h_num {
                exact_count += 1;
                findings.push(DuplicateForensicFinding {
                    candidate_voucher_id: v.id,
                    candidate_voucher_number: v.voucher_number.clone(),
                    candidate_voucher_type: v.voucher_type.as_str().to_owned(),
                    candidate_date: v.voucher_date,
                    matched_voucher_id: h.voucher_id,
                    matched_batch_id: h.batch_id,
                    matched_batch_name: h.batch_name.clone(),
                    matched_voucher_number: h.voucher_number.clone(),
                    matched_date: h.voucher_date,
                    match_kind: DuplicateMatchKind::ExactVoucherNumber,
                    confidence_bps: 10_000,
                    reason: format!(
                        "Exact {} voucher number '{}' also exists in batch {}",
                        v.voucher_type.as_str(),
                        h.voucher_number,
                        h.batch_name.as_deref().unwrap_or("prior import")
                    ),
                });
                continue;
            }

            if v.voucher_date == h.voucher_date
                && !v_party.is_empty()
                && v_party == h_party
                && v_amt == h.amount
            {
                composite_count += 1;
                findings.push(DuplicateForensicFinding {
                    candidate_voucher_id: v.id,
                    candidate_voucher_number: v.voucher_number.clone(),
                    candidate_voucher_type: v.voucher_type.as_str().to_owned(),
                    candidate_date: v.voucher_date,
                    matched_voucher_id: h.voucher_id,
                    matched_batch_id: h.batch_id,
                    matched_batch_name: h.batch_name.clone(),
                    matched_voucher_number: h.voucher_number.clone(),
                    matched_date: h.voucher_date,
                    match_kind: DuplicateMatchKind::CompositeDatePartyAmount,
                    confidence_bps: 9_500,
                    reason: format!(
                        "Same date ({}), party, and exact amount ({v_amt}) despite differing voucher number ('{}' vs '{}')",
                        v.voucher_date, v.voucher_number, h.voucher_number
                    ),
                });
                continue;
            }

            let day_delta = (v.voucher_date - h.voucher_date).num_days().abs();
            if v_amt == h.amount && day_delta <= 2 && !v_party.is_empty() && !h_party.is_empty() {
                let score = jaro_winkler(&v_party, &h_party);
                if score >= 0.85 {
                    let confidence_bps = (score * 9000.0).round().clamp(7500.0, 9000.0) as u16;
                    fuzzy_count += 1;
                    findings.push(DuplicateForensicFinding {
                        candidate_voucher_id: v.id,
                        candidate_voucher_number: v.voucher_number.clone(),
                        candidate_voucher_type: v.voucher_type.as_str().to_owned(),
                        candidate_date: v.voucher_date,
                        matched_voucher_id: h.voucher_id,
                        matched_batch_id: h.batch_id,
                        matched_batch_name: h.batch_name.clone(),
                        matched_voucher_number: h.voucher_number.clone(),
                        matched_date: h.voucher_date,
                        match_kind: DuplicateMatchKind::FuzzyNearDuplicate,
                        confidence_bps,
                        reason: format!(
                            "Near-duplicate: identical amount {v_amt} within ±{day_delta}d and {:.0}% party similarity",
                            score * 100.0
                        ),
                    });
                }
            }
        }
    }

    DuplicateForensicReport {
        scanned_candidates: candidates.len(),
        scanned_historical: historical.len(),
        exact_count,
        composite_count,
        fuzzy_count,
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accounting::{
        EntryDirection, LedgerReference, PostingState, ValidationState, VoucherEntry,
        VoucherProvenance, VoucherType,
    };
    use common::{CompanyId, CurrencyCode, ImportJobId, Money, VoucherEntryId};

    fn mk_candidate(vnum: &str, party: &str, date: &str, amt: &str) -> CanonicalVoucher {
        let cur = CurrencyCode::inr();
        let m = Money::parse_decimal_str(amt, cur.clone()).unwrap();
        CanonicalVoucher {
            id: VoucherId::new(),
            company_id: CompanyId::new(),
            voucher_type: VoucherType::Purchase,
            voucher_number: vnum.to_owned(),
            reference: String::new(),
            voucher_date: NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap(),
            party_ledger: Some(LedgerReference::unresolved(party)),
            narration: "Test".to_owned(),
            currency: cur,
            entries: vec![
                VoucherEntry {
                    id: VoucherEntryId::new(),
                    ledger: LedgerReference::unresolved("Purchase"),
                    direction: EntryDirection::Debit,
                    amount: m.clone(),
                    is_party_line: false,
                    bill_allocations: vec![],
                    cost_centre_allocations: vec![],
                    source_row_ids: vec![],
                },
                VoucherEntry {
                    id: VoucherEntryId::new(),
                    ledger: LedgerReference::unresolved(party),
                    direction: EntryDirection::Credit,
                    amount: m,
                    is_party_line: true,
                    bill_allocations: vec![],
                    cost_centre_allocations: vec![],
                    source_row_ids: vec![],
                },
            ],
            tax_details: vec![],
            inventory_lines: vec![],
            provenance: VoucherProvenance {
                import_job_id: ImportJobId::new(),
                worksheet_name: "Sheet1".to_owned(),
                source_row_ids: vec![],
                row_numbers: vec![2],
                cell_refs: vec![],
            },
            grouping_key: vnum.to_owned(),
            grouping_explanation: "Exact".to_owned(),
            validation_state: ValidationState::Valid,
            posting_state: PostingState::Unposted,
        }
    }

    #[test]
    fn detects_exact_composite_and_fuzzy_duplicates() {
        let c1 = mk_candidate("PUR-100", "Acme Supplies", "2026-04-10", "5000.00");
        let c2 = mk_candidate("PUR-101-ALT", "Beta Traders", "2026-04-12", "2400.00");
        let c3 = mk_candidate("PUR-102-NEW", "Gamma Enterprises", "2026-04-15", "8800.00");
        let c4 = mk_candidate("PUR-999", "Unique Vendor", "2026-04-20", "1234.00");

        let hist = vec![
            HistoricalVoucherRef {
                voucher_id: VoucherId::new(),
                batch_id: Some(BatchId::new()),
                batch_name: Some("April Week 1".to_owned()),
                voucher_type: "Purchase".to_owned(),
                voucher_number: "PUR-100".to_owned(),
                voucher_date: NaiveDate::from_ymd_opt(2026, 4, 10).unwrap(),
                party_ledger_name: Some("Acme Supplies".to_owned()),
                amount: Decimal::new(500000, 2),
            },
            HistoricalVoucherRef {
                voucher_id: VoucherId::new(),
                batch_id: Some(BatchId::new()),
                batch_name: Some("April Week 1".to_owned()),
                voucher_type: "Purchase".to_owned(),
                voucher_number: "PUR-101".to_owned(),
                voucher_date: NaiveDate::from_ymd_opt(2026, 4, 12).unwrap(),
                party_ledger_name: Some("Beta Traders".to_owned()),
                amount: Decimal::new(240000, 2),
            },
            HistoricalVoucherRef {
                voucher_id: VoucherId::new(),
                batch_id: Some(BatchId::new()),
                batch_name: Some("April Week 1".to_owned()),
                voucher_type: "Purchase".to_owned(),
                voucher_number: "PUR-OLD".to_owned(),
                voucher_date: NaiveDate::from_ymd_opt(2026, 4, 14).unwrap(),
                party_ledger_name: Some("Gamma Enterprise".to_owned()),
                amount: Decimal::new(880000, 2),
            },
        ];

        let report = analyze_cross_batch_duplicates(&[c1, c2, c3, c4], &hist);
        assert_eq!(report.exact_count, 1);
        assert_eq!(report.composite_count, 1);
        assert_eq!(report.fuzzy_count, 1);
        assert_eq!(report.findings.len(), 3);
    }
}
