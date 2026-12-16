//! Two-way reconciliation diff engine comparing local canonical vouchers against a Tally DayBook snapshot.

use accounting::CanonicalVoucher;
use chrono::NaiveDate;
use common::VoucherId;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteVoucherSnapshot {
    pub voucher_type: String,
    pub voucher_number: String,
    pub voucher_date: Option<NaiveDate>,
    pub party_ledger_name: Option<String>,
    pub guid: Option<String>,
    #[serde(with = "rust_decimal::serde::str")]
    pub total_debit: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub total_credit: Decimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffStatus {
    Matched,
    AmountMismatch,
    DateMismatch,
    PartyMismatch,
    MissingInTally,
    ExtraInTally,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoucherDiffItem {
    pub status: DiffStatus,
    pub local_voucher_id: Option<VoucherId>,
    pub voucher_type: String,
    pub voucher_number: String,
    pub local_date: Option<NaiveDate>,
    pub remote_date: Option<NaiveDate>,
    pub local_party: Option<String>,
    pub remote_party: Option<String>,
    #[serde(default, with = "rust_decimal::serde::str_option")]
    pub local_amount: Option<Decimal>,
    #[serde(default, with = "rust_decimal::serde::str_option")]
    pub remote_amount: Option<Decimal>,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TwoWayDiffReport {
    pub total_local: usize,
    pub total_remote: usize,
    pub matched_count: usize,
    pub mismatch_count: usize,
    pub missing_in_tally_count: usize,
    pub extra_in_tally_count: usize,
    pub items: Vec<VoucherDiffItem>,
}

fn norm(s: &str) -> String {
    s.trim().to_ascii_lowercase()
}

fn local_gross_amount(v: &CanonicalVoucher) -> Decimal {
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

fn remote_gross_amount(r: &RemoteVoucherSnapshot) -> Decimal {
    r.total_debit.max(r.total_credit)
}

/// Computes a deterministic two-way reconciliation diff between local `CanonicalVoucher`s
/// and remote `RemoteVoucherSnapshot`s parsed from Tally DayBook XML/JSON.
#[must_use]
pub fn compute_two_way_diff(
    local_vouchers: &[CanonicalVoucher],
    remote_vouchers: &[RemoteVoucherSnapshot],
) -> TwoWayDiffReport {
    let mut used_remote = HashSet::new();
    let mut items = Vec::with_capacity(local_vouchers.len() + remote_vouchers.len());
    let mut matched_count = 0usize;
    let mut mismatch_count = 0usize;
    let mut missing_in_tally_count = 0usize;

    for v in local_vouchers {
        let v_type_norm = norm(v.voucher_type.as_str());
        let v_num_norm = norm(&v.voucher_number);
        let v_party_norm = norm(
            v.party_ledger
                .as_ref()
                .map(|p| p.ledger_name.as_str())
                .unwrap_or(""),
        );
        let v_amt = local_gross_amount(v);

        let matched_idx = if !v_num_norm.is_empty() {
            remote_vouchers.iter().enumerate().position(|(idx, r)| {
                !used_remote.contains(&idx)
                    && norm(&r.voucher_type) == v_type_norm
                    && norm(&r.voucher_number) == v_num_norm
            })
        } else {
            remote_vouchers.iter().enumerate().position(|(idx, r)| {
                !used_remote.contains(&idx)
                    && norm(&r.voucher_type) == v_type_norm
                    && r.voucher_date == Some(v.voucher_date)
                    && norm(r.party_ledger_name.as_deref().unwrap_or("")) == v_party_norm
                    && remote_gross_amount(r) == v_amt
            })
        };

        if let Some(r_idx) = matched_idx {
            used_remote.insert(r_idx);
            let r = &remote_vouchers[r_idx];
            let r_amt = remote_gross_amount(r);
            let r_party = r.party_ledger_name.as_deref().unwrap_or("");

            let status = if v_amt != r_amt {
                mismatch_count += 1;
                DiffStatus::AmountMismatch
            } else if r.voucher_date != Some(v.voucher_date) {
                mismatch_count += 1;
                DiffStatus::DateMismatch
            } else if !v_party_norm.is_empty() && norm(r_party) != v_party_norm {
                mismatch_count += 1;
                DiffStatus::PartyMismatch
            } else {
                matched_count += 1;
                DiffStatus::Matched
            };

            let summary = match status {
                DiffStatus::Matched => {
                    format!(
                        "Matched {} {} ({})",
                        v.voucher_type.as_str(),
                        v.voucher_number,
                        v_amt
                    )
                }
                DiffStatus::AmountMismatch => {
                    format!("Amount mismatch: local {v_amt} vs Tally {r_amt}")
                }
                DiffStatus::DateMismatch => format!(
                    "Date mismatch: local {} vs Tally {:?}",
                    v.voucher_date, r.voucher_date
                ),
                DiffStatus::PartyMismatch => format!(
                    "Party mismatch: local '{}' vs Tally '{}'",
                    v.party_ledger
                        .as_ref()
                        .map(|p| p.ledger_name.as_str())
                        .unwrap_or(""),
                    r_party
                ),
                DiffStatus::MissingInTally | DiffStatus::ExtraInTally => unreachable!(),
            };

            items.push(VoucherDiffItem {
                status,
                local_voucher_id: Some(v.id),
                voucher_type: v.voucher_type.as_str().to_owned(),
                voucher_number: v.voucher_number.clone(),
                local_date: Some(v.voucher_date),
                remote_date: r.voucher_date,
                local_party: v.party_ledger.as_ref().map(|p| p.ledger_name.clone()),
                remote_party: r.party_ledger_name.clone(),
                local_amount: Some(v_amt),
                remote_amount: Some(r_amt),
                summary,
            });
        } else {
            missing_in_tally_count += 1;
            items.push(VoucherDiffItem {
                status: DiffStatus::MissingInTally,
                local_voucher_id: Some(v.id),
                voucher_type: v.voucher_type.as_str().to_owned(),
                voucher_number: v.voucher_number.clone(),
                local_date: Some(v.voucher_date),
                remote_date: None,
                local_party: v.party_ledger.as_ref().map(|p| p.ledger_name.clone()),
                remote_party: None,
                local_amount: Some(v_amt),
                remote_amount: None,
                summary: format!(
                    "Present locally ({} {}) but missing in Tally DayBook",
                    v.voucher_type.as_str(),
                    v.voucher_number
                ),
            });
        }
    }

    let mut extra_in_tally_count = 0usize;
    for (idx, r) in remote_vouchers.iter().enumerate() {
        if used_remote.contains(&idx) {
            continue;
        }
        extra_in_tally_count += 1;
        let r_amt = remote_gross_amount(r);
        items.push(VoucherDiffItem {
            status: DiffStatus::ExtraInTally,
            local_voucher_id: None,
            voucher_type: r.voucher_type.clone(),
            voucher_number: r.voucher_number.clone(),
            local_date: None,
            remote_date: r.voucher_date,
            local_party: None,
            remote_party: r.party_ledger_name.clone(),
            local_amount: None,
            remote_amount: Some(r_amt),
            summary: format!(
                "Present in Tally DayBook ({} {}) but absent in local batch",
                r.voucher_type, r.voucher_number
            ),
        });
    }

    TwoWayDiffReport {
        total_local: local_vouchers.len(),
        total_remote: remote_vouchers.len(),
        matched_count,
        mismatch_count,
        missing_in_tally_count,
        extra_in_tally_count,
        items,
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

    fn mk_local(vnum: &str, party: &str, date: &str, amt: &str) -> CanonicalVoucher {
        let cur = CurrencyCode::inr();
        let m = Money::parse_decimal_str(amt, cur.clone()).unwrap();
        CanonicalVoucher {
            id: VoucherId::new(),
            company_id: CompanyId::new(),
            voucher_type: VoucherType::Sales,
            voucher_number: vnum.to_owned(),
            reference: String::new(),
            voucher_date: NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap(),
            party_ledger: Some(LedgerReference::unresolved(party)),
            narration: "Test".to_owned(),
            currency: cur,
            entries: vec![
                VoucherEntry {
                    id: VoucherEntryId::new(),
                    ledger: LedgerReference::unresolved(party),
                    direction: EntryDirection::Debit,
                    amount: m.clone(),
                    is_party_line: true,
                    bill_allocations: vec![],
                    cost_centre_allocations: vec![],
                    source_row_ids: vec![],
                },
                VoucherEntry {
                    id: VoucherEntryId::new(),
                    ledger: LedgerReference::unresolved("Sales"),
                    direction: EntryDirection::Credit,
                    amount: m,
                    is_party_line: false,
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
    fn computes_all_two_way_diff_statuses() {
        let locals = vec![
            mk_local("INV-1", "Acme Corp", "2026-04-10", "1000.00"),
            mk_local("INV-2", "Beta Corp", "2026-04-11", "2000.00"),
            mk_local("INV-3", "Gamma Corp", "2026-04-12", "3000.00"),
            mk_local("INV-4", "Delta Corp", "2026-04-13", "4000.00"),
            mk_local("INV-5", "Missing Co", "2026-04-14", "5000.00"),
        ];
        let remotes = vec![
            RemoteVoucherSnapshot {
                voucher_type: "Sales".to_owned(),
                voucher_number: "inv-1".to_owned(),
                voucher_date: NaiveDate::from_ymd_opt(2026, 4, 10),
                party_ledger_name: Some("Acme Corp".to_owned()),
                guid: None,
                total_debit: Decimal::new(100000, 2),
                total_credit: Decimal::new(100000, 2),
            },
            RemoteVoucherSnapshot {
                voucher_type: "Sales".to_owned(),
                voucher_number: "INV-2".to_owned(),
                voucher_date: NaiveDate::from_ymd_opt(2026, 4, 11),
                party_ledger_name: Some("Beta Corp".to_owned()),
                guid: None,
                total_debit: Decimal::new(205000, 2),
                total_credit: Decimal::new(205000, 2),
            },
            RemoteVoucherSnapshot {
                voucher_type: "Sales".to_owned(),
                voucher_number: "INV-3".to_owned(),
                voucher_date: NaiveDate::from_ymd_opt(2026, 4, 15),
                party_ledger_name: Some("Gamma Corp".to_owned()),
                guid: None,
                total_debit: Decimal::new(300000, 2),
                total_credit: Decimal::new(300000, 2),
            },
            RemoteVoucherSnapshot {
                voucher_type: "Sales".to_owned(),
                voucher_number: "INV-4".to_owned(),
                voucher_date: NaiveDate::from_ymd_opt(2026, 4, 13),
                party_ledger_name: Some("Other Party".to_owned()),
                guid: None,
                total_debit: Decimal::new(400000, 2),
                total_credit: Decimal::new(400000, 2),
            },
            RemoteVoucherSnapshot {
                voucher_type: "Sales".to_owned(),
                voucher_number: "INV-EXTRA".to_owned(),
                voucher_date: NaiveDate::from_ymd_opt(2026, 4, 16),
                party_ledger_name: Some("Extra Co".to_owned()),
                guid: None,
                total_debit: Decimal::new(90000, 2),
                total_credit: Decimal::new(90000, 2),
            },
        ];

        let report = compute_two_way_diff(&locals, &remotes);
        assert_eq!(report.matched_count, 1);
        assert_eq!(report.mismatch_count, 3);
        assert_eq!(report.missing_in_tally_count, 1);
        assert_eq!(report.extra_in_tally_count, 1);
        assert_eq!(report.items[0].status, DiffStatus::Matched);
        assert_eq!(report.items[1].status, DiffStatus::AmountMismatch);
        assert_eq!(report.items[2].status, DiffStatus::DateMismatch);
        assert_eq!(report.items[3].status, DiffStatus::PartyMismatch);
        assert_eq!(report.items[4].status, DiffStatus::MissingInTally);
        assert_eq!(report.items[5].status, DiffStatus::ExtraInTally);
    }
}
