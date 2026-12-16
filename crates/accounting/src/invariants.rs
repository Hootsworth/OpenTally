use crate::voucher::{CanonicalVoucher, EntryDirection, VoucherType};
use common::Money;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountingInvariantViolation {
    pub code: String,
    pub message: String,
    pub field_path: String,
}

/// Evaluates pure accounting invariants on a `CanonicalVoucher` without mutating it.
#[must_use]
pub fn check_voucher_invariants(voucher: &CanonicalVoucher) -> Vec<AccountingInvariantViolation> {
    let mut violations = Vec::new();

    if voucher.entries.len() < 2 {
        violations.push(AccountingInvariantViolation {
            code: "ACC_TOO_FEW_ENTRIES".to_owned(),
            message: "A double-entry voucher requires at least 2 ledger entries".to_owned(),
            field_path: "entries".to_owned(),
        });
    }

    let mut has_debit = false;
    let mut has_credit = false;
    let mut dr_sum = Money::zero(voucher.currency.clone());
    let mut cr_sum = Money::zero(voucher.currency.clone());

    for (idx, entry) in voucher.entries.iter().enumerate() {
        if entry.ledger.ledger_name.trim().is_empty() {
            violations.push(AccountingInvariantViolation {
                code: "ACC_EMPTY_LEDGER".to_owned(),
                message: format!("Entry {} has an empty ledger name", idx + 1),
                field_path: format!("entries[{idx}].ledger.ledger_name"),
            });
        }
        if entry.amount.currency() != &voucher.currency {
            violations.push(AccountingInvariantViolation {
                code: "ACC_CURRENCY_MISMATCH".to_owned(),
                message: format!(
                    "Entry {} currency {} does not match voucher currency {}",
                    idx + 1,
                    entry.amount.currency(),
                    voucher.currency
                ),
                field_path: format!("entries[{idx}].amount.currency"),
            });
            continue;
        }
        if entry.amount.is_negative() || entry.amount.is_zero() {
            violations.push(AccountingInvariantViolation {
                code: "ACC_NON_POSITIVE_ENTRY".to_owned(),
                message: format!(
                    "Entry {} amount must be strictly positive (use EntryDirection for Dr/Cr)",
                    idx + 1
                ),
                field_path: format!("entries[{idx}].amount"),
            });
        }

        // Check bill allocation sum if present
        if !entry.bill_allocations.is_empty() {
            let mut bill_sum = Money::zero(voucher.currency.clone());
            for b in &entry.bill_allocations {
                if b.amount.is_negative() || b.amount.is_zero() {
                    violations.push(AccountingInvariantViolation {
                        code: "ACC_BILL_NON_POSITIVE".to_owned(),
                        message: "Bill allocation amount must be positive".to_owned(),
                        field_path: format!("entries[{idx}].bill_allocations"),
                    });
                } else if let Ok(next) = bill_sum.checked_add(&b.amount) {
                    bill_sum = next;
                }
            }
            if bill_sum != entry.amount {
                violations.push(AccountingInvariantViolation {
                    code: "ACC_BILL_SUM_MISMATCH".to_owned(),
                    message: format!(
                        "Bill allocations total {} does not equal entry amount {}",
                        bill_sum.to_canonical_string(),
                        entry.amount.to_canonical_string()
                    ),
                    field_path: format!("entries[{idx}].bill_allocations"),
                });
            }
        }

        // Check cost-centre allocation sum if present
        if !entry.cost_centre_allocations.is_empty() {
            let mut cc_sum = Money::zero(voucher.currency.clone());
            for cc in &entry.cost_centre_allocations {
                if cc.amount.is_negative() || cc.amount.is_zero() {
                    violations.push(AccountingInvariantViolation {
                        code: "ACC_CC_NON_POSITIVE".to_owned(),
                        message: "Cost-centre allocation amount must be positive".to_owned(),
                        field_path: format!("entries[{idx}].cost_centre_allocations"),
                    });
                } else if let Ok(next) = cc_sum.checked_add(&cc.amount) {
                    cc_sum = next;
                }
            }
            if cc_sum != entry.amount {
                violations.push(AccountingInvariantViolation {
                    code: "ACC_CC_SUM_MISMATCH".to_owned(),
                    message: format!(
                        "Cost-centre allocations total {} does not equal entry amount {}",
                        cc_sum.to_canonical_string(),
                        entry.amount.to_canonical_string()
                    ),
                    field_path: format!("entries[{idx}].cost_centre_allocations"),
                });
            }
        }

        match entry.direction {
            EntryDirection::Debit => {
                has_debit = true;
                if let Ok(next) = dr_sum.checked_add(&entry.amount) {
                    dr_sum = next;
                }
            }
            EntryDirection::Credit => {
                has_credit = true;
                if let Ok(next) = cr_sum.checked_add(&entry.amount) {
                    cr_sum = next;
                }
            }
        }
    }

    if !has_debit || !has_credit {
        violations.push(AccountingInvariantViolation {
            code: "ACC_MISSING_DR_OR_CR".to_owned(),
            message: "Voucher must contain at least one Debit and one Credit entry".to_owned(),
            field_path: "entries".to_owned(),
        });
    }

    if dr_sum != cr_sum {
        violations.push(AccountingInvariantViolation {
            code: "ACC_UNBALANCED_VOUCHER".to_owned(),
            message: format!(
                "Voucher is unbalanced: Debit {} != Credit {}",
                dr_sum.to_canonical_string(),
                cr_sum.to_canonical_string()
            ),
            field_path: "entries".to_owned(),
        });
    }

    // Voucher-type structural requirements
    match voucher.voucher_type {
        VoucherType::Sales
        | VoucherType::Purchase
        | VoucherType::DebitNote
        | VoucherType::CreditNote => {
            if voucher
                .party_ledger
                .as_ref()
                .map(|p| p.ledger_name.trim().is_empty())
                .unwrap_or(true)
            {
                violations.push(AccountingInvariantViolation {
                    code: "ACC_PARTY_REQUIRED".to_owned(),
                    message: format!(
                        "{} voucher requires a party ledger",
                        voucher.voucher_type.as_str()
                    ),
                    field_path: "party_ledger".to_owned(),
                });
            }
        }
        VoucherType::Payment
        | VoucherType::Receipt
        | VoucherType::Journal
        | VoucherType::Contra => {}
    }

    violations
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voucher::{LedgerReference, VoucherEntry, VoucherProvenance};
    use chrono::NaiveDate;
    use common::{CompanyId, CurrencyCode, ImportJobId, SourceRowId, VoucherEntryId, VoucherId};
    use proptest::prelude::*;
    use rust_decimal::Decimal;

    fn sample_voucher(dr_str: &str, cr_str: &str) -> CanonicalVoucher {
        let cur = CurrencyCode::inr();
        CanonicalVoucher {
            id: VoucherId::new(),
            company_id: CompanyId::new(),
            voucher_type: VoucherType::Sales,
            voucher_number: "INV-1".to_owned(),
            reference: "".to_owned(),
            voucher_date: NaiveDate::from_ymd_opt(2026, 3, 25).unwrap(),
            party_ledger: Some(LedgerReference::unresolved("Acme Corp")),
            narration: "Test".to_owned(),
            currency: cur.clone(),
            entries: vec![
                VoucherEntry {
                    id: VoucherEntryId::new(),
                    ledger: LedgerReference::unresolved("Acme Corp"),
                    direction: EntryDirection::Debit,
                    amount: Money::parse_decimal_str(dr_str, cur.clone()).unwrap(),
                    is_party_line: true,
                    bill_allocations: vec![],
                    cost_centre_allocations: vec![],
                    source_row_ids: vec![SourceRowId::new()],
                },
                VoucherEntry {
                    id: VoucherEntryId::new(),
                    ledger: LedgerReference::unresolved("Sales"),
                    direction: EntryDirection::Credit,
                    amount: Money::parse_decimal_str(cr_str, cur).unwrap(),
                    is_party_line: false,
                    bill_allocations: vec![],
                    cost_centre_allocations: vec![],
                    source_row_ids: vec![SourceRowId::new()],
                },
            ],
            tax_details: vec![],
            inventory_lines: vec![],
            provenance: VoucherProvenance {
                import_job_id: ImportJobId::new(),
                worksheet_name: "Sheet1".to_owned(),
                source_row_ids: vec![],
                row_numbers: vec![2],
                cell_refs: vec!["Sheet1!A2".to_owned()],
            },
            grouping_key: "K1".to_owned(),
            grouping_explanation: "CompositeKey".to_owned(),
            validation_state: Default::default(),
            posting_state: Default::default(),
        }
    }

    #[test]
    fn detects_even_one_paisa_imbalance() {
        let v = sample_voucher("1000.00", "1000.01");
        let errs = check_voucher_invariants(&v);
        assert!(errs.iter().any(|e| e.code == "ACC_UNBALANCED_VOUCHER"));
    }

    proptest! {
        #[test]
        fn balanced_vouchers_and_reversals_always_balance(paise in 1i64..100_000_000i64) {
            let amt = Decimal::new(paise, 2);
            let amt_s = format!("{amt:.2}");
            let v = sample_voucher(&amt_s, &amt_s);
            prop_assert!(check_voucher_invariants(&v).is_empty());
            let rev = v.build_reversal(NaiveDate::from_ymd_opt(2026, 3, 26).unwrap(), "REV".to_owned());
            prop_assert!(check_voucher_invariants(&rev).is_empty());
        }
    }
}
