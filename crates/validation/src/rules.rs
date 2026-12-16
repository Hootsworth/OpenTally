use crate::engine::{HistoricalVoucherFingerprint, ValidationContext};
use crate::issue::{Severity, ValidationIssue};
use accounting::{check_voucher_invariants, CanonicalVoucher, MasterMatchStatus, VoucherType};
use chrono::NaiveDate;
use common::Money;
use master_data::{match_master_name, MasterKind, MatchOutcome};
use std::collections::{HashMap, HashSet};

const RULE_VER: &str = "1.0.0";

pub fn run_structural_and_balance_rules(v: &CanonicalVoucher, issues: &mut Vec<ValidationIssue>) {
    let row_id = v.provenance.source_row_ids.first().copied();
    let cell_ref = v.provenance.cell_refs.first().cloned();

    if v.voucher_number.trim().is_empty()
        && matches!(
            v.voucher_type,
            VoucherType::Sales
                | VoucherType::Purchase
                | VoucherType::DebitNote
                | VoucherType::CreditNote
        )
    {
        issues.push(ValidationIssue::new(
            "VAL_STRUCT_VCH_NUM_MISSING",
            Severity::Warning,
            format!(
                "{} voucher has an empty voucher number; duplicate detection reliability is reduced",
                v.voucher_type.as_str()
            ),
            "rule.structural.voucher_number",
            RULE_VER,
            Some(v.id),
            row_id,
            cell_ref.clone(),
            "voucher_number",
            Some("Provide a voucher/invoice number or configure automatic numbering".to_owned()),
        ));
    }

    if v.narration.len() > 2000 {
        issues.push(ValidationIssue::new(
            "VAL_STRUCT_NARRATION_LONG",
            Severity::Warning,
            "Narration exceeds 2000 characters and may be truncated by older Tally versions",
            "rule.structural.narration_length",
            RULE_VER,
            Some(v.id),
            row_id,
            cell_ref.clone(),
            "narration",
            Some("Shorten narration text".to_owned()),
        ));
    }

    for inv in check_voucher_invariants(v) {
        let code = match inv.code.as_str() {
            "ACC_UNBALANCED_VOUCHER" | "ACC_MISSING_DR_OR_CR" => "VAL_BAL_UNBALANCED",
            "ACC_BILL_SUM_MISMATCH" | "ACC_BILL_NON_POSITIVE" => "VAL_BILL_MISMATCH",
            "ACC_CC_SUM_MISMATCH" | "ACC_CC_NON_POSITIVE" => "VAL_CC_MISMATCH",
            _ => "VAL_STRUCT_INVARIANT",
        };
        issues.push(ValidationIssue::new(
            code,
            Severity::Error,
            inv.message,
            format!("rule.invariant.{}", inv.code.to_ascii_lowercase()),
            RULE_VER,
            Some(v.id),
            row_id,
            cell_ref.clone(),
            inv.field_path,
            None,
        ));
    }
}

pub fn run_date_and_period_rules(
    v: &CanonicalVoucher,
    ctx: &ValidationContext,
    issues: &mut Vec<ValidationIssue>,
) {
    let row_id = v.provenance.source_row_ids.first().copied();
    let cell_ref = v.provenance.cell_refs.first().cloned();

    let min_sane = NaiveDate::from_ymd_opt(1990, 1, 1).unwrap();
    if v.voucher_date < min_sane {
        issues.push(ValidationIssue::new(
            "VAL_DATE_INVALID_OR_MISSING",
            Severity::Error,
            format!(
                "Voucher date {} is invalid or before 1990-01-01",
                v.voucher_date
            ),
            "rule.date.sane_range",
            RULE_VER,
            Some(v.id),
            row_id,
            cell_ref.clone(),
            "voucher_date",
            Some("Verify mapped date column and DateLocale".to_owned()),
        ));
        return;
    }

    if let (Some(start), Some(end)) = (ctx.fiscal_year_start, ctx.fiscal_year_end) {
        if v.voucher_date < start || v.voucher_date > end {
            issues.push(ValidationIssue::new(
                "VAL_DATE_OUTSIDE_PERIOD",
                Severity::Error,
                format!(
                    "Voucher date {} falls outside configured company accounting period {}..={}",
                    v.voucher_date, start, end
                ),
                "rule.date.accounting_period",
                RULE_VER,
                Some(v.id),
                row_id,
                cell_ref,
                "voucher_date",
                Some("Adjust voucher date or update company fiscal period bounds".to_owned()),
            ));
        }
    }
}

pub fn run_master_existence_rules(
    v: &CanonicalVoucher,
    ctx: &ValidationContext,
    issues: &mut Vec<ValidationIssue>,
) {
    let row_id = v.provenance.source_row_ids.first().copied();
    let cell_ref = v.provenance.cell_refs.first().cloned();

    if ctx.masters.is_empty() {
        issues.push(ValidationIssue::new(
            "VAL_MASTER_NO_CATALOG",
            Severity::Warning,
            "No company master-data snapshot or list is loaded; ledger existence cannot be verified locally",
            "rule.master.catalog_presence",
            RULE_VER,
            Some(v.id),
            row_id,
            cell_ref,
            "entries",
            Some("Fetch masters from Tally or import a master CSV list in Master-Data Manager".to_owned()),
        ));
        return;
    }

    for (idx, entry) in v.entries.iter().enumerate() {
        let name = entry.ledger.ledger_name.trim();
        if name.is_empty() {
            continue;
        }
        // If user already explicitly approved fuzzy / selected / proposed master, honor it
        if matches!(
            entry.ledger.match_status,
            MasterMatchStatus::Exact
                | MasterMatchStatus::FuzzyApproved
                | MasterMatchStatus::ManuallySelected
                | MasterMatchStatus::ProposedCreation
        ) {
            continue;
        }

        match match_master_name(MasterKind::Ledger, name, &ctx.masters) {
            MatchOutcome::Exact(_) => {}
            MatchOutcome::FuzzyCandidates(cands) => {
                let top = &cands[0];
                issues.push(ValidationIssue::new(
                    "VAL_MASTER_FUZZY_APPROVAL_REQUIRED",
                    Severity::Error,
                    format!(
                        "Ledger '{name}' is not an exact match; closest advisory candidate is '{}' ({:.1}%)",
                        top.master.name,
                        f64::from(top.score_bps) / 100.0
                    ),
                    "rule.master.ledger_existence",
                    RULE_VER,
                    Some(v.id),
                    entry.source_row_ids.first().copied().or(row_id),
                    cell_ref.clone(),
                    format!("entries[{idx}].ledger.ledger_name"),
                    Some(format!("Review and approve match to '{}' or create new master", top.master.name)),
                ));
            }
            MatchOutcome::Ambiguous(matches) => {
                issues.push(ValidationIssue::new(
                    "VAL_MASTER_AMBIGUOUS",
                    Severity::Error,
                    format!(
                        "Ledger '{name}' matches {} ambiguous masters",
                        matches.len()
                    ),
                    "rule.master.ledger_existence",
                    RULE_VER,
                    Some(v.id),
                    entry.source_row_ids.first().copied().or(row_id),
                    cell_ref.clone(),
                    format!("entries[{idx}].ledger.ledger_name"),
                    Some("Select the intended master manually in Master-Data Manager".to_owned()),
                ));
            }
            MatchOutcome::Missing => {
                issues.push(ValidationIssue::new(
                    "VAL_MASTER_LEDGER_MISSING",
                    Severity::Error,
                    format!("Ledger '{name}' does not exist in company master catalog"),
                    "rule.master.ledger_existence",
                    RULE_VER,
                    Some(v.id),
                    entry.source_row_ids.first().copied().or(row_id),
                    cell_ref.clone(),
                    format!("entries[{idx}].ledger.ledger_name"),
                    Some(
                        "Map to an existing ledger or propose master creation with a parent group"
                            .to_owned(),
                    ),
                ));
            }
        }
    }

    for (idx, item) in v.inventory_lines.iter().enumerate() {
        let item_name = item.stock_item_name.trim();
        if item_name.is_empty() {
            continue;
        }
        if matches!(
            match_master_name(MasterKind::StockItem, item_name, &ctx.masters),
            MatchOutcome::Missing
        ) {
            issues.push(ValidationIssue::new(
                "VAL_MASTER_STOCK_ITEM_MISSING",
                Severity::Warning,
                format!("Stock Item '{item_name}' does not exist in company master catalog"),
                "rule.master.stock_item_existence",
                RULE_VER,
                Some(v.id),
                row_id,
                cell_ref.clone(),
                format!("inventory_lines[{idx}].stock_item_name"),
                Some(
                    "Fetch Stock Items from Tally or add to Master CSV before Item Invoice import"
                        .to_owned(),
                ),
            ));
        }
    }
}

pub fn run_voucher_specific_rules(
    v: &CanonicalVoucher,
    ctx: &ValidationContext,
    issues: &mut Vec<ValidationIssue>,
) {
    let row_id = v.provenance.source_row_ids.first().copied();
    let cell_ref = v.provenance.cell_refs.first().cloned();

    match v.voucher_type {
        VoucherType::Contra => {
            // Check against master parents if catalog is loaded: Contra should only involve Cash/Bank groups
            if !ctx.masters.is_empty() {
                for (idx, entry) in v.entries.iter().enumerate() {
                    if let MatchOutcome::Exact(m) = match_master_name(
                        MasterKind::Ledger,
                        &entry.ledger.ledger_name,
                        &ctx.masters,
                    ) {
                        if let Some(parent) = &m.parent_name {
                            let p = parent.to_ascii_lowercase();
                            if !p.contains("cash") && !p.contains("bank") {
                                issues.push(ValidationIssue::new(
                                    "VAL_VTYPE_CONTRA_NON_CASH_BANK",
                                    Severity::Error,
                                    format!(
                                        "Contra voucher ledger '{}' belongs to group '{}', expected Cash/Bank",
                                        entry.ledger.ledger_name, parent
                                    ),
                                    "rule.voucher_type.contra_cash_bank",
                                    RULE_VER,
                                    Some(v.id),
                                    row_id,
                                    cell_ref.clone(),
                                    format!("entries[{idx}].ledger"),
                                    Some("Change voucher type to Journal/Payment/Receipt or choose a Cash/Bank ledger".to_owned()),
                                ));
                            }
                        }
                    }
                }
            }
        }
        VoucherType::Payment | VoucherType::Receipt => {
            if !ctx.masters.is_empty() {
                let has_cash_or_bank = v.entries.iter().any(|entry| {
                    if let MatchOutcome::Exact(m) = match_master_name(
                        MasterKind::Ledger,
                        &entry.ledger.ledger_name,
                        &ctx.masters,
                    ) {
                        m.parent_name
                            .as_deref()
                            .map(|p| {
                                let lp = p.to_ascii_lowercase();
                                lp.contains("cash") || lp.contains("bank")
                            })
                            .unwrap_or(false)
                    } else {
                        false
                    }
                });
                if !has_cash_or_bank {
                    issues.push(ValidationIssue::new(
                        "VAL_VTYPE_CASH_OR_BANK_REQUIRED",
                        Severity::Warning,
                        format!(
                            "{} voucher has no ledger classified under Cash-in-Hand or Bank Accounts",
                            v.voucher_type.as_str()
                        ),
                        "rule.voucher_type.payment_receipt_cash_bank",
                        RULE_VER,
                        Some(v.id),
                        row_id,
                        cell_ref,
                        "entries",
                        Some("Verify payment/receipt cash or bank leg".to_owned()),
                    ));
                }
            }
        }
        VoucherType::Sales
        | VoucherType::Purchase
        | VoucherType::Journal
        | VoucherType::DebitNote
        | VoucherType::CreditNote => {}
    }
}

pub fn run_gst_and_inventory_rules(v: &CanonicalVoucher, issues: &mut Vec<ValidationIssue>) {
    let row_id = v.provenance.source_row_ids.first().copied();
    let cell_ref = v.provenance.cell_refs.first().cloned();

    for (idx, tax) in v.tax_details.iter().enumerate() {
        let has_intra = !tax.cgst_amount.is_zero() || !tax.sgst_amount.is_zero();
        let has_inter = !tax.igst_amount.is_zero();
        if has_intra && has_inter {
            issues.push(ValidationIssue::new(
                "VAL_GST_MIXED_INTRA_INTER",
                Severity::Error,
                "Tax detail contains both CGST/SGST and IGST on the same line",
                "rule.gst.intra_vs_inter",
                RULE_VER,
                Some(v.id),
                row_id,
                cell_ref.clone(),
                format!("tax_details[{idx}]"),
                Some("Use either CGST+SGST (intra-state) or IGST (inter-state)".to_owned()),
            ));
        }
        if tax.cgst_amount != tax.sgst_amount && has_intra {
            issues.push(ValidationIssue::new(
                "VAL_GST_CGST_SGST_UNEQUAL",
                Severity::Error,
                format!(
                    "CGST ({}) does not equal SGST ({})",
                    tax.cgst_amount.to_canonical_string(),
                    tax.sgst_amount.to_canonical_string()
                ),
                "rule.gst.cgst_sgst_symmetry",
                RULE_VER,
                Some(v.id),
                row_id,
                cell_ref.clone(),
                format!("tax_details[{idx}]"),
                None,
            ));
        }

        if let Some(gstin) = tax
            .party_gstin
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Err(reason) = accounting::validate_gstin(gstin) {
                issues.push(ValidationIssue::new(
                    "VAL_GST_INVALID_GSTIN",
                    Severity::Error,
                    reason,
                    "rule.gst.gstin_format",
                    RULE_VER,
                    Some(v.id),
                    row_id,
                    cell_ref.clone(),
                    format!("tax_details[{idx}].party_gstin"),
                    Some("Verify the 15-character party GSTIN before approval".to_owned()),
                ));
            } else if let Some(pos) = tax
                .place_of_supply
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let code_prefix = &gstin[0..2];
                let pos_lower = pos.to_ascii_lowercase();
                let matches_code = pos_lower.starts_with(code_prefix);
                let matches_state = accounting::gst_state_name(code_prefix)
                    .map(|name| {
                        let nl = name.to_ascii_lowercase();
                        pos_lower.contains(&nl) || nl.contains(&pos_lower)
                    })
                    .unwrap_or(false);
                if !matches_code && !matches_state {
                    issues.push(ValidationIssue::new(
                        "VAL_GST_POS_STATE_MISMATCH",
                        Severity::Warning,
                        format!(
                            "Place of Supply '{pos}' differs from GSTIN state prefix '{code_prefix}' ({})",
                            accounting::gst_state_name(code_prefix).unwrap_or("Unknown")
                        ),
                        "rule.gst.place_of_supply",
                        RULE_VER,
                        Some(v.id),
                        row_id,
                        cell_ref.clone(),
                        format!("tax_details[{idx}].place_of_supply"),
                        Some("Confirm whether supply is inter-state or correct Place of Supply".to_owned()),
                    ));
                }
            }
        }

        if let Some(hsn) = tax
            .hsn_sac
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let valid_hsn =
                matches!(hsn.len(), 4 | 6 | 8) && hsn.bytes().all(|b| b.is_ascii_digit());
            if !valid_hsn {
                issues.push(ValidationIssue::new(
                    "VAL_GST_INVALID_HSN",
                    Severity::Warning,
                    format!("HSN/SAC '{hsn}' should be 4, 6, or 8 numeric digits"),
                    "rule.gst.hsn_sac",
                    RULE_VER,
                    Some(v.id),
                    row_id,
                    cell_ref.clone(),
                    format!("tax_details[{idx}].hsn_sac"),
                    Some("Verify HSN/SAC code length against GST tariff table".to_owned()),
                ));
            }
        }
    }

    if matches!(
        v.voucher_type,
        VoucherType::DebitNote | VoucherType::CreditNote
    ) {
        let has_orig_inv = v.tax_details.iter().any(|t| {
            t.original_invoice_number
                .as_deref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false)
        }) || !v.reference.trim().is_empty();
        if !has_orig_inv {
            issues.push(ValidationIssue::new(
                "VAL_GST_NOTE_ORIG_INV_MISSING",
                Severity::Warning,
                format!(
                    "{} is missing original invoice number or reference",
                    v.voucher_type.as_str()
                ),
                "rule.gst.note_original_invoice",
                RULE_VER,
                Some(v.id),
                row_id,
                cell_ref.clone(),
                "tax_details[0].original_invoice_number",
                Some("Add OriginalInvoiceNumber or Reference for GST Note reporting".to_owned()),
            ));
        }
    }

    for (idx, item) in v.inventory_lines.iter().enumerate() {
        if let (Some(mfg), Some(exp)) = (item.mfg_date, item.expiry_date) {
            if exp < mfg {
                issues.push(ValidationIssue::new(
                    "VAL_INV_EXPIRY_BEFORE_MFG",
                    Severity::Error,
                    format!(
                        "Inventory item '{}' expiry date ({}) precedes manufacturing date ({})",
                        item.stock_item_name, exp, mfg
                    ),
                    "rule.inventory.expiry_date",
                    RULE_VER,
                    Some(v.id),
                    row_id,
                    cell_ref.clone(),
                    format!("inventory_lines[{idx}].expiry_date"),
                    None,
                ));
            }
        }

        let disc = item.discount_percent.unwrap_or(rust_decimal::Decimal::ZERO);
        if disc.is_sign_negative() || disc > rust_decimal::Decimal::new(100, 0) {
            issues.push(ValidationIssue::new(
                "VAL_INV_INVALID_DISCOUNT",
                Severity::Error,
                format!(
                    "Inventory item '{}' discount ({}%) must be between 0% and 100%",
                    item.stock_item_name, disc
                ),
                "rule.inventory.discount_range",
                RULE_VER,
                Some(v.id),
                row_id,
                cell_ref.clone(),
                format!("inventory_lines[{idx}].discount_percent"),
                None,
            ));
        }

        if item.quantity.is_sign_negative() || item.quantity.is_zero() {
            issues.push(ValidationIssue::new(
                "VAL_INV_NON_POSITIVE_QTY",
                Severity::Error,
                format!(
                    "Inventory line '{}' quantity must be positive",
                    item.stock_item_name
                ),
                "rule.inventory.quantity_positive",
                RULE_VER,
                Some(v.id),
                row_id,
                cell_ref.clone(),
                format!("inventory_lines[{idx}].quantity"),
                None,
            ));
        } else if let Ok(gross) = item
            .rate
            .checked_mul_decimal(item.quantity, common::RoundingPolicy::HalfAwayFromZero)
        {
            let factor = (rust_decimal::Decimal::new(100, 0)
                - disc.clamp(
                    rust_decimal::Decimal::ZERO,
                    rust_decimal::Decimal::new(100, 0),
                ))
                / rust_decimal::Decimal::new(100, 0);
            if let Ok(expected) =
                gross.checked_mul_decimal(factor, common::RoundingPolicy::HalfAwayFromZero)
            {
                let diff = expected
                    .checked_sub(&item.amount)
                    .map(|d| d.amount().abs())
                    .unwrap_or_default();
                // Allow <= 0.01 rounding tolerance only as Info/Warning if exact differs
                if !item.amount.is_zero() && diff > rust_decimal::Decimal::new(1, 2) {
                    issues.push(ValidationIssue::new(
                        "VAL_INV_QTY_RATE_MISMATCH",
                        Severity::Error,
                        format!(
                            "Inventory item '{}': qty × rate after discount ({}) != line amount ({})",
                            item.stock_item_name,
                            expected.to_canonical_string(),
                            item.amount.to_canonical_string()
                        ),
                        "rule.inventory.qty_times_rate",
                        RULE_VER,
                        Some(v.id),
                        row_id,
                        cell_ref.clone(),
                        format!("inventory_lines[{idx}].amount"),
                        None,
                    ));
                }
            }
        }
    }
}

pub fn run_duplicate_detection_rules(
    vouchers: &[CanonicalVoucher],
    ctx: &ValidationContext,
    issues: &mut Vec<ValidationIssue>,
) {
    let mut seen_in_batch: HashMap<(String, String, String, String), common::VoucherId> =
        HashMap::new();
    let historical: HashSet<(String, String, String, String)> = ctx
        .historical_vouchers
        .iter()
        .map(HistoricalVoucherFingerprint::key)
        .collect();

    for v in vouchers {
        if v.voucher_number.trim().is_empty() {
            continue;
        }
        let dr_str = v
            .total_debits()
            .unwrap_or_else(|_| Money::zero(v.currency.clone()))
            .to_canonical_string();
        let fp = (
            v.voucher_type.as_str().to_owned(),
            v.voucher_date.format("%Y-%m-%d").to_string(),
            v.party_ledger
                .as_ref()
                .map(|p| p.ledger_name.trim().to_ascii_lowercase())
                .unwrap_or_default(),
            format!(
                "{}::{}",
                v.voucher_number.trim().to_ascii_lowercase(),
                dr_str
            ),
        );

        let row_id = v.provenance.source_row_ids.first().copied();
        let cell_ref = v.provenance.cell_refs.first().cloned();

        if historical.contains(&fp) {
            issues.push(ValidationIssue::new(
                "VAL_DUP_HISTORICAL_POSTED",
                Severity::Error,
                format!(
                    "Voucher {} {} ({}) matches a previously posted voucher in this company",
                    v.voucher_type.as_str(),
                    v.voucher_number,
                    v.voucher_date
                ),
                "rule.duplicate.historical",
                RULE_VER,
                Some(v.id),
                row_id,
                cell_ref.clone(),
                "voucher_number",
                Some("Verify whether this voucher was already posted before approving".to_owned()),
            ));
        }

        if let Some(first_id) = seen_in_batch.get(&fp) {
            issues.push(ValidationIssue::new(
                "VAL_DUP_INTRA_BATCH",
                Severity::Error,
                format!(
                    "Duplicate voucher {} {} ({}) within the same import batch (matches voucher {})",
                    v.voucher_type.as_str(),
                    v.voucher_number,
                    v.voucher_date,
                    first_id
                ),
                "rule.duplicate.intra_batch",
                RULE_VER,
                Some(v.id),
                row_id,
                cell_ref,
                "voucher_number",
                Some("Merge or remove the duplicate voucher group".to_owned()),
            ));
        } else {
            seen_in_batch.insert(fp, v.id);
        }
    }
}

pub fn run_tally_compatibility_rules(
    v: &CanonicalVoucher,
    ctx: &ValidationContext,
    issues: &mut Vec<ValidationIssue>,
) {
    let row_id = v.provenance.source_row_ids.first().copied();
    let cell_ref = v.provenance.cell_refs.first().cloned();

    if ctx.target_company_name.trim().is_empty() {
        issues.push(ValidationIssue::new(
            "VAL_TALLY_COMPANY_EMPTY",
            Severity::Error,
            "Target Tally company name (SVCURRENTCOMPANY) is not configured",
            "rule.tally.company_configured",
            RULE_VER,
            Some(v.id),
            row_id,
            cell_ref.clone(),
            "company_id",
            Some("Set the exact Tally Company Name in Company Profile".to_owned()),
        ));
    }

    if !v.inventory_lines.is_empty() && !ctx.target_supports_inventory {
        issues.push(ValidationIssue::new(
            "VAL_TALLY_INVENTORY_UNSUPPORTED",
            Severity::Warning,
            "Voucher contains inventory lines, but target Tally profile is configured without inventory",
            "rule.tally.inventory_capability",
            RULE_VER,
            Some(v.id),
            row_id,
            cell_ref,
            "inventory_lines",
            None,
        ));
    }
}
