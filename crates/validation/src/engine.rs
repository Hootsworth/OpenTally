use crate::issue::{ResolutionStatus, Severity, ValidationIssue};
use crate::rules::{
    run_date_and_period_rules, run_duplicate_detection_rules, run_gst_and_inventory_rules,
    run_master_existence_rules, run_structural_and_balance_rules, run_tally_compatibility_rules,
    run_voucher_specific_rules,
};
use accounting::CanonicalVoucher;
use chrono::NaiveDate;
use master_data::MasterEntity;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoricalVoucherFingerprint {
    pub voucher_type: String,
    pub voucher_date: String,
    pub party_ledger: String,
    pub voucher_number: String,
    pub total_debit: String,
}

impl HistoricalVoucherFingerprint {
    #[must_use]
    pub fn key(&self) -> (String, String, String, String) {
        (
            self.voucher_type.clone(),
            self.voucher_date.clone(),
            self.party_ledger.trim().to_ascii_lowercase(),
            format!(
                "{}::{}",
                self.voucher_number.trim().to_ascii_lowercase(),
                self.total_debit
            ),
        )
    }
}

#[derive(Debug, Clone, Default)]
pub struct ValidationContext {
    pub target_company_name: String,
    pub fiscal_year_start: Option<NaiveDate>,
    pub fiscal_year_end: Option<NaiveDate>,
    pub masters: Vec<MasterEntity>,
    pub historical_vouchers: Vec<HistoricalVoucherFingerprint>,
    pub target_supports_inventory: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationReport {
    pub issues: Vec<ValidationIssue>,
    pub error_count: usize,
    pub warning_count: usize,
    pub info_count: usize,
    pub open_blocking_errors: usize,
    pub open_warnings: usize,
}

impl ValidationReport {
    #[must_use]
    pub fn from_issues(issues: Vec<ValidationIssue>) -> Self {
        let error_count = issues
            .iter()
            .filter(|i| i.severity == Severity::Error)
            .count();
        let warning_count = issues
            .iter()
            .filter(|i| i.severity == Severity::Warning)
            .count();
        let info_count = issues
            .iter()
            .filter(|i| i.severity == Severity::Info)
            .count();
        let open_blocking_errors = issues.iter().filter(|i| i.is_blocking()).count();
        let open_warnings = issues
            .iter()
            .filter(|i| {
                i.severity == Severity::Warning && i.resolution_status == ResolutionStatus::Open
            })
            .count();
        Self {
            issues,
            error_count,
            warning_count,
            info_count,
            open_blocking_errors,
            open_warnings,
        }
    }

    #[must_use]
    pub fn can_approve(&self, warnings_acknowledged: bool) -> bool {
        self.open_blocking_errors == 0 && (self.open_warnings == 0 || warnings_acknowledged)
    }
}

/// Runs all validation rules deterministically without mutating input vouchers.
#[must_use]
pub fn validate_vouchers(
    vouchers: &[CanonicalVoucher],
    ctx: &ValidationContext,
) -> ValidationReport {
    let mut issues = Vec::new();
    for v in vouchers {
        run_structural_and_balance_rules(v, &mut issues);
        run_date_and_period_rules(v, ctx, &mut issues);
        run_master_existence_rules(v, ctx, &mut issues);
        run_voucher_specific_rules(v, ctx, &mut issues);
        run_gst_and_inventory_rules(v, &mut issues);
        run_tally_compatibility_rules(v, ctx, &mut issues);
    }
    run_duplicate_detection_rules(vouchers, ctx, &mut issues);
    ValidationReport::from_issues(issues)
}

#[cfg(test)]
mod tests {
    use super::*;
    use accounting::{
        EntryDirection, LedgerReference, VoucherEntry, VoucherProvenance, VoucherType,
    };
    use common::{
        CompanyId, CurrencyCode, ImportJobId, MasterId, Money, VoucherEntryId, VoucherId,
    };
    use master_data::{MasterKind, MasterSource};

    fn balanced_sales_voucher(
        co: CompanyId,
        date: NaiveDate,
        party: &str,
        vnum: &str,
    ) -> CanonicalVoucher {
        let cur = CurrencyCode::inr();
        CanonicalVoucher {
            id: VoucherId::new(),
            company_id: co,
            voucher_type: VoucherType::Sales,
            voucher_number: vnum.to_owned(),
            reference: "".to_owned(),
            voucher_date: date,
            party_ledger: Some(LedgerReference::unresolved(party)),
            narration: "Sale".to_owned(),
            currency: cur.clone(),
            entries: vec![
                VoucherEntry {
                    id: VoucherEntryId::new(),
                    ledger: LedgerReference::unresolved(party),
                    direction: EntryDirection::Debit,
                    amount: Money::parse_decimal_str("100.00", cur.clone()).unwrap(),
                    is_party_line: true,
                    bill_allocations: vec![],
                    cost_centre_allocations: vec![],
                    source_row_ids: vec![],
                },
                VoucherEntry {
                    id: VoucherEntryId::new(),
                    ledger: LedgerReference::unresolved("Sales A/c"),
                    direction: EntryDirection::Credit,
                    amount: Money::parse_decimal_str("100.00", cur).unwrap(),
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
                cell_refs: vec!["Sheet1!A2".to_owned()],
            },
            grouping_key: vnum.to_owned(),
            grouping_explanation: "CompositeKey".to_owned(),
            validation_state: Default::default(),
            posting_state: Default::default(),
        }
    }

    #[test]
    fn balanced_voucher_is_not_valid_when_master_missing_or_date_out_of_period() {
        let co = CompanyId::new();
        let v = balanced_sales_voucher(
            co,
            NaiveDate::from_ymd_opt(2024, 1, 15).unwrap(),
            "Unknown Party",
            "INV-1",
        );
        let ctx = ValidationContext {
            target_company_name: "Test Co".to_owned(),
            fiscal_year_start: Some(NaiveDate::from_ymd_opt(2025, 4, 1).unwrap()),
            fiscal_year_end: Some(NaiveDate::from_ymd_opt(2026, 3, 31).unwrap()),
            masters: vec![MasterEntity {
                id: MasterId::new(),
                company_id: co,
                kind: MasterKind::Ledger,
                name: "Sales A/c".to_owned(),
                parent_name: Some("Sales Accounts".to_owned()),
                source: MasterSource::TallySnapshot,
            }],
            historical_vouchers: vec![],
            target_supports_inventory: false,
        };
        let report = validate_vouchers(&[v], &ctx);
        assert!(!report.can_approve(true));
        assert!(report
            .issues
            .iter()
            .any(|i| i.code == "VAL_DATE_OUTSIDE_PERIOD"));
        assert!(report
            .issues
            .iter()
            .any(|i| i.code == "VAL_MASTER_LEDGER_MISSING"));
    }

    #[test]
    fn detects_intra_batch_duplicates() {
        let co = CompanyId::new();
        let d = NaiveDate::from_ymd_opt(2026, 3, 25).unwrap();
        let v1 = balanced_sales_voucher(co, d, "Acme", "INV-99");
        let v2 = balanced_sales_voucher(co, d, "Acme", "INV-99");
        let ctx = ValidationContext {
            target_company_name: "Test Co".to_owned(),
            masters: vec![
                MasterEntity {
                    id: MasterId::new(),
                    company_id: co,
                    kind: MasterKind::Ledger,
                    name: "Acme".to_owned(),
                    parent_name: Some("Sundry Debtors".to_owned()),
                    source: MasterSource::TallySnapshot,
                },
                MasterEntity {
                    id: MasterId::new(),
                    company_id: co,
                    kind: MasterKind::Ledger,
                    name: "Sales A/c".to_owned(),
                    parent_name: Some("Sales Accounts".to_owned()),
                    source: MasterSource::TallySnapshot,
                },
            ],
            ..Default::default()
        };
        let report = validate_vouchers(&[v1, v2], &ctx);
        assert!(report
            .issues
            .iter()
            .any(|i| i.code == "VAL_DUP_INTRA_BATCH"));
    }

    #[test]
    fn validates_gstin_hsn_pos_and_credit_note_rules() {
        let co = CompanyId::new();
        let d = NaiveDate::from_ymd_opt(2026, 4, 10).unwrap();
        let mut v = balanced_sales_voucher(co, d, "Acme", "CN-01");
        v.voucher_type = VoucherType::CreditNote;
        let cur = CurrencyCode::inr();
        v.tax_details.push(accounting::TaxDetail {
            tax_regime: "GST".to_owned(),
            supply_type: "IntraState".to_owned(),
            taxable_amount: Money::parse_decimal_str("100.00", cur.clone()).unwrap(),
            cgst_amount: Money::zero(cur.clone()),
            sgst_amount: Money::zero(cur.clone()),
            igst_amount: Money::zero(cur.clone()),
            cess_amount: Money::zero(cur),
            hsn_sac: Some("99".to_owned()),
            party_gstin: Some("27AAPFU0939F1Z0".to_owned()), // bad checksum unless happens to be 0 -> wait, check!
            place_of_supply: Some("Karnataka".to_owned()),
            reverse_charge: false,
            original_invoice_number: None,
            original_invoice_date: None,
        });
        // Guarantee an invalid GSTIN string for deterministic test
        v.tax_details[0].party_gstin = Some("BADGSTIN123".to_owned());

        let report = validate_vouchers(&[v.clone()], &ValidationContext::default());
        assert!(report
            .issues
            .iter()
            .any(|i| i.code == "VAL_GST_INVALID_GSTIN"));
        assert!(report
            .issues
            .iter()
            .any(|i| i.code == "VAL_GST_INVALID_HSN"));
        assert!(report
            .issues
            .iter()
            .any(|i| i.code == "VAL_GST_NOTE_ORIG_INV_MISSING"));

        // Valid GSTIN with mismatching POS triggers POS warning
        let chk = accounting::gst::compute_gstin_checksum(b"27AAPFU0939F1Z").unwrap();
        v.tax_details[0].party_gstin = Some(format!("27AAPFU0939F1Z{chk}"));
        let report2 = validate_vouchers(&[v], &ValidationContext::default());
        assert!(!report2
            .issues
            .iter()
            .any(|i| i.code == "VAL_GST_INVALID_GSTIN"));
        assert!(report2
            .issues
            .iter()
            .any(|i| i.code == "VAL_GST_POS_STATE_MISMATCH"));
    }

    #[test]
    fn validates_discounted_inventory_expiry_and_stock_master() {
        let co = CompanyId::new();
        let d = NaiveDate::from_ymd_opt(2026, 6, 1).unwrap();
        let mut v = balanced_sales_voucher(co, d, "Acme", "INV-ITEM-1");
        let cur = CurrencyCode::inr();
        // 2 * 1000 * (1 - 10%) = 1800 -> valid discount math, but invalid expiry & missing stock master
        v.inventory_lines.push(accounting::InventoryLine {
            stock_item_name: "Laptop Pro".to_owned(),
            godown_name: Some("Main Warehouse".to_owned()),
            unit_name: "Nos".to_owned(),
            quantity: rust_decimal::Decimal::new(2, 0),
            rate: Money::parse_decimal_str("1000.00", cur.clone()).unwrap(),
            amount: Money::parse_decimal_str("1800.00", cur.clone()).unwrap(),
            discount_percent: Some(rust_decimal::Decimal::new(10, 0)),
            batch_name: Some("B-01".to_owned()),
            mfg_date: Some(NaiveDate::from_ymd_opt(2026, 6, 10).unwrap()),
            expiry_date: Some(NaiveDate::from_ymd_opt(2026, 5, 1).unwrap()),
            ledger_name: Some("Sales A/c".to_owned()),
        });
        let ctx = ValidationContext {
            target_company_name: "Test Co".to_owned(),
            masters: vec![
                MasterEntity {
                    id: MasterId::new(),
                    company_id: co,
                    kind: MasterKind::Ledger,
                    name: "Acme".to_owned(),
                    parent_name: Some("Sundry Debtors".to_owned()),
                    source: MasterSource::TallySnapshot,
                },
                MasterEntity {
                    id: MasterId::new(),
                    company_id: co,
                    kind: MasterKind::Ledger,
                    name: "Sales A/c".to_owned(),
                    parent_name: Some("Sales Accounts".to_owned()),
                    source: MasterSource::TallySnapshot,
                },
            ],
            ..Default::default()
        };

        let rep = validate_vouchers(&[v.clone()], &ctx);
        assert!(rep
            .issues
            .iter()
            .any(|i| i.code == "VAL_INV_EXPIRY_BEFORE_MFG"));
        assert!(rep
            .issues
            .iter()
            .any(|i| i.code == "VAL_MASTER_STOCK_ITEM_MISSING"));
        assert!(!rep
            .issues
            .iter()
            .any(|i| i.code == "VAL_INV_QTY_RATE_MISMATCH"));

        v.inventory_lines[0].discount_percent = Some(rust_decimal::Decimal::new(120, 0));
        let rep2 = validate_vouchers(&[v], &ctx);
        assert!(rep2
            .issues
            .iter()
            .any(|i| i.code == "VAL_INV_INVALID_DISCOUNT"));
    }
}
