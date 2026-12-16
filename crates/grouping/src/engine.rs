use crate::strategy::{GroupingPredicate, GroupingStrategy};
use accounting::{
    BillAllocation, BillRefType, CanonicalVoucher, CostCentreAllocation, EntryDirection,
    InventoryLine, LedgerReference, PostingState, TaxDetail, ValidationState, VoucherEntry,
    VoucherProvenance, VoucherType,
};
use chrono::NaiveDate;
use common::{
    AppError, CompanyId, CurrencyCode, ImportJobId, Money, Result, SourceRowId, VoucherEntryId,
    VoucherId,
};
use mapping::TargetField;
use normalization::NormalizedRecord;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupingSnapshot {
    pub strategy: GroupingStrategy,
    pub vouchers: Vec<CanonicalVoucher>,
}

/// Groups normalized records into canonical vouchers with explainable keys and full provenance.
pub fn group_normalized_records(
    company_id: CompanyId,
    import_job_id: ImportJobId,
    default_currency: &CurrencyCode,
    records: &[NormalizedRecord],
    strategy: &GroupingStrategy,
) -> Result<GroupingSnapshot> {
    let mut ordered_keys: Vec<String> = Vec::new();
    let mut buckets: BTreeMap<String, (String, Vec<&NormalizedRecord>)> = BTreeMap::new();
    let mut seq_counter = 0usize;
    let mut current_seq_key: Option<(String, String)> = None;

    for rec in records {
        let (key, explanation) = match strategy {
            GroupingStrategy::ExactKey { field } => {
                let val = rec.get(*field).unwrap_or("");
                if val.is_empty() {
                    seq_counter += 1;
                    (
                        format!("{company_id}::UNGROUPED_ROW_{}", rec.row_number),
                        format!(
                            "ExactKey({field:?}) empty at row {}; isolated",
                            rec.row_number
                        ),
                    )
                } else {
                    (
                        format!("{company_id}::{field:?}={val}"),
                        format!("ExactKey({field:?}) = '{val}'"),
                    )
                }
            }
            GroupingStrategy::CompositeKey { fields } => {
                let mut parts = Vec::with_capacity(fields.len() + 1);
                parts.push(format!("co={company_id}"));
                let mut desc = Vec::with_capacity(fields.len());
                for f in fields {
                    let v = rec.get(*f).unwrap_or("");
                    parts.push(format!("{f:?}={v}"));
                    desc.push(format!("{f:?}='{v}'"));
                }
                (
                    parts.join("|"),
                    format!("CompositeKey({})", desc.join(", ")),
                )
            }
            GroupingStrategy::Sequential { anchor_fields } => {
                let is_anchor = anchor_fields
                    .iter()
                    .any(|f| rec.get(*f).map(|v| !v.trim().is_empty()).unwrap_or(false));
                if is_anchor || current_seq_key.is_none() {
                    seq_counter += 1;
                    let anchor_summary: Vec<String> = anchor_fields
                        .iter()
                        .filter_map(|f| rec.get(*f).map(|v| format!("{f:?}='{v}'")))
                        .collect();
                    let k = format!("{company_id}::SEQ_{seq_counter}");
                    let exp = format!(
                        "Sequential group #{seq_counter} started at row {} ({})",
                        rec.row_number,
                        anchor_summary.join(", ")
                    );
                    current_seq_key = Some((k.clone(), exp.clone()));
                    (k, exp)
                } else {
                    current_seq_key.clone().unwrap()
                }
            }
            GroupingStrategy::RuleBased {
                rules,
                fallback_fields,
            } => {
                let matched = rules.iter().find(|r| match &r.predicate {
                    GroupingPredicate::Equals { field, value } => rec
                        .get(*field)
                        .map(|v| v.eq_ignore_ascii_case(value))
                        .unwrap_or(false),
                    GroupingPredicate::NotEmpty { field } => rec
                        .get(*field)
                        .map(|v| !v.trim().is_empty())
                        .unwrap_or(false),
                });
                let (label, fields) = match matched {
                    Some(rule) => (
                        format!("Rule({})", rule.rule_id),
                        rule.key_fields.as_slice(),
                    ),
                    None => ("RuleFallback".to_owned(), fallback_fields.as_slice()),
                };
                let mut parts = vec![format!("co={company_id}"), label.clone()];
                let mut desc = Vec::new();
                for f in fields {
                    let v = rec.get(*f).unwrap_or("");
                    parts.push(format!("{f:?}={v}"));
                    desc.push(format!("{f:?}='{v}'"));
                }
                (parts.join("|"), format!("{label}({})", desc.join(", ")))
            }
            GroupingStrategy::ManualPerRow => (
                format!("{company_id}::ROW_{}", rec.row_number),
                format!("ManualPerRow(row={})", rec.row_number),
            ),
        };

        if !buckets.contains_key(&key) {
            ordered_keys.push(key.clone());
            buckets.insert(key.clone(), (explanation, vec![rec]));
        } else if let Some(entry) = buckets.get_mut(&key) {
            entry.1.push(rec);
        }
    }

    let mut vouchers = Vec::with_capacity(ordered_keys.len());
    for key in ordered_keys {
        if let Some((explanation, rows)) = buckets.remove(&key) {
            vouchers.push(build_voucher_from_rows(
                company_id,
                import_job_id,
                default_currency,
                &key,
                &explanation,
                &rows,
            )?);
        }
    }

    Ok(GroupingSnapshot {
        strategy: strategy.clone(),
        vouchers,
    })
}

fn build_voucher_from_rows(
    company_id: CompanyId,
    import_job_id: ImportJobId,
    default_currency: &CurrencyCode,
    grouping_key: &str,
    grouping_explanation: &str,
    rows: &[&NormalizedRecord],
) -> Result<CanonicalVoucher> {
    let first = rows.first().ok_or_else(|| {
        AppError::accounting(
            "ERR_EMPTY_GROUP",
            "Cannot build voucher from empty row group",
        )
    })?;

    let vtype_str = rows
        .iter()
        .find_map(|r| r.get(TargetField::VoucherType))
        .unwrap_or("Journal");
    let voucher_type = VoucherType::parse(vtype_str).unwrap_or(VoucherType::Journal);

    let date_str = rows
        .iter()
        .find_map(|r| r.get(TargetField::VoucherDate))
        .unwrap_or("1970-01-01");
    let voucher_date = NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
        .unwrap_or_else(|_| NaiveDate::from_ymd_opt(1970, 1, 1).unwrap());

    let voucher_number = rows
        .iter()
        .find_map(|r| r.get(TargetField::VoucherNumber))
        .unwrap_or("")
        .to_owned();
    let reference = rows
        .iter()
        .find_map(|r| r.get(TargetField::Reference))
        .unwrap_or("")
        .to_owned();
    let party_name = rows
        .iter()
        .find_map(|r| r.get(TargetField::PartyLedger))
        .filter(|s| !s.trim().is_empty())
        .map(ToOwned::to_owned);
    let narration = rows
        .iter()
        .find_map(|r| r.get(TargetField::Narration))
        .unwrap_or("")
        .to_owned();

    let currency_str = rows
        .iter()
        .find_map(|r| r.get(TargetField::Currency))
        .unwrap_or(default_currency.as_str());
    let currency = CurrencyCode::new(currency_str, default_currency.scale())
        .unwrap_or_else(|_| default_currency.clone());

    let mut entries = Vec::new();
    let mut tax_details = Vec::new();
    let mut inventory_lines = Vec::new();
    let mut source_row_ids = Vec::with_capacity(rows.len());
    let mut row_numbers = Vec::with_capacity(rows.len());
    let mut cell_refs = Vec::new();

    for rec in rows {
        source_row_ids.push(rec.source_row_id);
        row_numbers.push(rec.row_number);
        for f in rec.fields.values() {
            if let Some(cr) = &f.source_cell {
                cell_refs.push(format!("{}!{}", cr.sheet_name, cr.a1_ref));
            }
        }

        let ledger_name = rec
            .get(TargetField::LedgerName)
            .or_else(|| rec.get(TargetField::PartyLedger))
            .unwrap_or("")
            .to_owned();

        let is_party_line = party_name
            .as_deref()
            .map(|p| p.eq_ignore_ascii_case(&ledger_name))
            .unwrap_or(false);

        let mut bill_allocs = Vec::new();
        let mut cc_allocs = Vec::new();

        // Determine entry direction and positive Money without silently altering values
        if let Some((dir, amt_money)) = extract_entry_direction_and_amount(rec, &currency)? {
            if let Some(bill_name) = rec.get(TargetField::BillName).filter(|s| !s.is_empty()) {
                let bill_type = match rec.get(TargetField::BillType) {
                    Some(t) if t.eq_ignore_ascii_case("Agst Ref") => BillRefType::AgstRef,
                    Some(t) if t.eq_ignore_ascii_case("Advance") => BillRefType::Advance,
                    Some(t) if t.eq_ignore_ascii_case("On Account") => BillRefType::OnAccount,
                    _ => BillRefType::NewRef,
                };
                bill_allocs.push(BillAllocation {
                    bill_type,
                    bill_name: bill_name.to_owned(),
                    amount: amt_money.clone(),
                    credit_period: rec
                        .get(TargetField::BillCreditPeriod)
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty()),
                });
            }

            if let Some(cc_name) = rec.get(TargetField::CostCentre).filter(|s| !s.is_empty()) {
                cc_allocs.push(CostCentreAllocation {
                    category_name: rec
                        .get(TargetField::CostCategory)
                        .unwrap_or("Primary Cost Category")
                        .to_owned(),
                    cost_centre_name: cc_name.to_owned(),
                    amount: amt_money.clone(),
                });
            }

            entries.push(VoucherEntry {
                id: VoucherEntryId::new(),
                ledger: LedgerReference::unresolved(ledger_name),
                direction: dir,
                amount: amt_money,
                is_party_line,
                bill_allocations: bill_allocs,
                cost_centre_allocations: cc_allocs,
                source_row_ids: vec![rec.source_row_id],
            });
        }

        // Optional TaxDetail extraction
        let has_tax_meta = rec.get(TargetField::TaxableAmount).is_some()
            || rec.get(TargetField::CgstAmount).is_some()
            || rec.get(TargetField::SgstAmount).is_some()
            || rec.get(TargetField::IgstAmount).is_some()
            || rec.get(TargetField::CessAmount).is_some()
            || rec.get(TargetField::HsnSac).is_some()
            || rec.get(TargetField::PartyGstin).is_some()
            || rec.get(TargetField::PlaceOfSupply).is_some()
            || rec.get(TargetField::ReverseCharge).is_some()
            || rec.get(TargetField::OriginalInvoiceNumber).is_some();

        if has_tax_meta {
            let taxable_money = rec
                .get(TargetField::TaxableAmount)
                .and_then(|s| Money::parse_decimal_str(s, currency.clone()).ok())
                .unwrap_or_else(|| Money::zero(currency.clone()));
            let cgst = parse_opt_money(rec.get(TargetField::CgstAmount), &currency);
            let sgst = parse_opt_money(rec.get(TargetField::SgstAmount), &currency);
            let igst = parse_opt_money(rec.get(TargetField::IgstAmount), &currency);
            let cess = parse_opt_money(rec.get(TargetField::CessAmount), &currency);
            let orig_date = rec
                .get(TargetField::OriginalInvoiceDate)
                .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok());
            tax_details.push(TaxDetail {
                tax_regime: "GST".to_owned(),
                supply_type: if igst.is_zero() {
                    "IntraState".to_owned()
                } else {
                    "InterState".to_owned()
                },
                taxable_amount: taxable_money,
                cgst_amount: cgst,
                sgst_amount: sgst,
                igst_amount: igst,
                cess_amount: cess,
                hsn_sac: rec
                    .get(TargetField::HsnSac)
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty()),
                party_gstin: rec
                    .get(TargetField::PartyGstin)
                    .map(|s| s.trim().to_ascii_uppercase())
                    .filter(|s| !s.is_empty()),
                place_of_supply: rec
                    .get(TargetField::PlaceOfSupply)
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty()),
                reverse_charge: rec
                    .get(TargetField::ReverseCharge)
                    .map(|s| s.trim().eq_ignore_ascii_case("true"))
                    .unwrap_or(false),
                original_invoice_number: rec
                    .get(TargetField::OriginalInvoiceNumber)
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty()),
                original_invoice_date: orig_date,
            });
        }

        // Optional InventoryLine extraction
        if let (Some(item), Some(qty_s), Some(rate_s)) = (
            rec.get(TargetField::StockItemName),
            rec.get(TargetField::Quantity),
            rec.get(TargetField::Rate),
        ) {
            if let (Ok(qty), Ok(rate)) = (
                Decimal::from_str(qty_s.trim()),
                Money::parse_decimal_str(rate_s, currency.clone()),
            ) {
                let line_amt = rec
                    .get(TargetField::Amount)
                    .and_then(|a| Money::parse_decimal_str(a, currency.clone()).ok())
                    .unwrap_or_else(|| Money::zero(currency.clone()));
                let disc = rec
                    .get(TargetField::DiscountPercent)
                    .and_then(|s| Decimal::from_str(s.trim()).ok());
                let mfg = rec
                    .get(TargetField::MfgDate)
                    .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok());
                let exp = rec
                    .get(TargetField::ExpiryDate)
                    .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok());
                inventory_lines.push(InventoryLine {
                    stock_item_name: item.to_owned(),
                    godown_name: rec.get(TargetField::GodownName).map(ToOwned::to_owned),
                    unit_name: rec.get(TargetField::UnitName).unwrap_or("Nos").to_owned(),
                    quantity: qty,
                    rate,
                    amount: line_amt,
                    discount_percent: disc,
                    batch_name: rec
                        .get(TargetField::BatchName)
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty()),
                    mfg_date: mfg,
                    expiry_date: exp,
                    ledger_name: rec
                        .get(TargetField::LedgerName)
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty()),
                });
            }
        }
    }

    Ok(CanonicalVoucher {
        id: VoucherId::new(),
        company_id,
        voucher_type,
        voucher_number,
        reference,
        voucher_date,
        party_ledger: party_name.map(LedgerReference::unresolved),
        narration,
        currency,
        entries,
        tax_details,
        inventory_lines,
        provenance: VoucherProvenance {
            import_job_id,
            worksheet_name: first.sheet_name.clone(),
            source_row_ids,
            row_numbers,
            cell_refs,
        },
        grouping_key: grouping_key.to_owned(),
        grouping_explanation: grouping_explanation.to_owned(),
        validation_state: ValidationState::Pending,
        posting_state: PostingState::Unposted,
    })
}

fn parse_opt_money(raw: Option<&str>, cur: &CurrencyCode) -> Money {
    raw.and_then(|s| Money::parse_decimal_str(s, cur.clone()).ok())
        .unwrap_or_else(|| Money::zero(cur.clone()))
}

fn extract_entry_direction_and_amount(
    rec: &NormalizedRecord,
    currency: &CurrencyCode,
) -> Result<Option<(EntryDirection, Money)>> {
    if let Some(dr_raw) = rec.get(TargetField::DebitAmount) {
        let dec = Decimal::from_str(dr_raw.trim()).map_err(|_| {
            AppError::accounting("ERR_BAD_DR_AMOUNT", "Invalid debit decimal amount")
        })?;
        if !dec.is_zero() {
            return Ok(Some((
                EntryDirection::Debit,
                Money::new(dec.abs(), currency.clone())?,
            )));
        }
    }

    if let Some(cr_raw) = rec.get(TargetField::CreditAmount) {
        let dec = Decimal::from_str(cr_raw.trim()).map_err(|_| {
            AppError::accounting("ERR_BAD_CR_AMOUNT", "Invalid credit decimal amount")
        })?;
        if !dec.is_zero() {
            return Ok(Some((
                EntryDirection::Credit,
                Money::new(dec.abs(), currency.clone())?,
            )));
        }
    }

    if let Some(amt_raw) = rec.get(TargetField::Amount) {
        let dec = Decimal::from_str(amt_raw.trim())
            .map_err(|_| AppError::accounting("ERR_BAD_AMOUNT", "Invalid decimal amount"))?;
        let dir = match rec.get(TargetField::DrCrIndicator) {
            Some(ind) if ind.eq_ignore_ascii_case("Debit") || ind.eq_ignore_ascii_case("Dr") => {
                EntryDirection::Debit
            }
            Some(ind) if ind.eq_ignore_ascii_case("Credit") || ind.eq_ignore_ascii_case("Cr") => {
                EntryDirection::Credit
            }
            _ => {
                if dec.is_sign_negative() {
                    EntryDirection::Debit
                } else {
                    EntryDirection::Credit
                }
            }
        };
        return Ok(Some((dir, Money::new(dec.abs(), currency.clone())?)));
    }

    Ok(None)
}

/// Splits specified source rows out of a voucher group into a new unposted voucher.
pub fn split_voucher_group(
    vouchers: &mut Vec<CanonicalVoucher>,
    voucher_id: VoucherId,
    split_row_ids: &[SourceRowId],
) -> Result<VoucherId> {
    let idx = vouchers
        .iter()
        .position(|v| v.id == voucher_id)
        .ok_or_else(|| AppError::not_found("ERR_VCH_NOT_FOUND", "Voucher not found for split"))?;

    if vouchers[idx].posting_state != PostingState::Unposted {
        return Err(AppError::batch_state(
            "ERR_SPLIT_POSTED",
            "Cannot split a voucher that has already been queued or posted",
        ));
    }

    let split_set: std::collections::HashSet<SourceRowId> = split_row_ids.iter().copied().collect();
    let orig = &mut vouchers[idx];

    let mut moved_entries = Vec::new();
    let mut kept_entries = Vec::new();
    for entry in orig.entries.drain(..) {
        if entry.source_row_ids.iter().any(|id| split_set.contains(id)) {
            moved_entries.push(entry);
        } else {
            kept_entries.push(entry);
        }
    }

    if moved_entries.is_empty() || kept_entries.is_empty() {
        orig.entries = if kept_entries.is_empty() {
            moved_entries
        } else {
            kept_entries
        };
        return Err(AppError::validation(
            "ERR_INVALID_SPLIT",
            "Split must leave at least one entry in both original and new vouchers",
        ));
    }

    orig.entries = kept_entries;
    let mut moved_row_ids = Vec::new();
    let mut kept_row_ids = Vec::new();
    for rid in orig.provenance.source_row_ids.drain(..) {
        if split_set.contains(&rid) {
            moved_row_ids.push(rid);
        } else {
            kept_row_ids.push(rid);
        }
    }
    orig.provenance.source_row_ids = kept_row_ids;
    orig.validation_state = ValidationState::Pending;

    let new_id = VoucherId::new();
    let new_voucher = CanonicalVoucher {
        id: new_id,
        company_id: orig.company_id,
        voucher_type: orig.voucher_type,
        voucher_number: orig.voucher_number.clone(),
        reference: orig.reference.clone(),
        voucher_date: orig.voucher_date,
        party_ledger: orig.party_ledger.clone(),
        narration: orig.narration.clone(),
        currency: orig.currency.clone(),
        entries: moved_entries,
        tax_details: Vec::new(),
        inventory_lines: Vec::new(),
        provenance: VoucherProvenance {
            import_job_id: orig.provenance.import_job_id,
            worksheet_name: orig.provenance.worksheet_name.clone(),
            source_row_ids: moved_row_ids,
            row_numbers: Vec::new(),
            cell_refs: orig.provenance.cell_refs.clone(),
        },
        grouping_key: format!("{}::SPLIT_{}", orig.grouping_key, new_id),
        grouping_explanation: format!("Manual split from voucher {}", orig.id),
        validation_state: ValidationState::Pending,
        posting_state: PostingState::Unposted,
    };

    vouchers.insert(idx + 1, new_voucher);
    Ok(new_id)
}

/// Merges `source_voucher_ids` into `target_voucher_id` prior to posting.
pub fn merge_voucher_groups(
    vouchers: &mut Vec<CanonicalVoucher>,
    target_voucher_id: VoucherId,
    source_voucher_ids: &[VoucherId],
) -> Result<()> {
    if source_voucher_ids.is_empty() || source_voucher_ids.contains(&target_voucher_id) {
        return Err(AppError::validation(
            "ERR_INVALID_MERGE",
            "Merge requires distinct source voucher IDs",
        ));
    }

    let target_pos = vouchers
        .iter()
        .position(|v| v.id == target_voucher_id)
        .ok_or_else(|| AppError::not_found("ERR_MERGE_TARGET", "Target voucher not found"))?;

    if vouchers[target_pos].posting_state != PostingState::Unposted {
        return Err(AppError::batch_state(
            "ERR_MERGE_POSTED",
            "Cannot merge into a voucher that is already queued or posted",
        ));
    }

    let merge_set: std::collections::HashSet<VoucherId> =
        source_voucher_ids.iter().copied().collect();
    let mut absorbed = Vec::new();
    let mut remaining = Vec::with_capacity(vouchers.len());
    for v in vouchers.drain(..) {
        if merge_set.contains(&v.id) {
            if v.posting_state != PostingState::Unposted {
                return Err(AppError::batch_state(
                    "ERR_MERGE_SOURCE_POSTED",
                    "Cannot merge a voucher that is already queued or posted",
                ));
            }
            absorbed.push(v);
        } else {
            remaining.push(v);
        }
    }
    *vouchers = remaining;

    let target = vouchers
        .iter_mut()
        .find(|v| v.id == target_voucher_id)
        .ok_or_else(|| AppError::not_found("ERR_MERGE_TARGET", "Target voucher vanished"))?;

    for src in absorbed {
        target.entries.extend(src.entries);
        target.tax_details.extend(src.tax_details);
        target.inventory_lines.extend(src.inventory_lines);
        target
            .provenance
            .source_row_ids
            .extend(src.provenance.source_row_ids);
        target
            .provenance
            .row_numbers
            .extend(src.provenance.row_numbers);
        target.provenance.cell_refs.extend(src.provenance.cell_refs);
    }
    target.grouping_explanation = format!(
        "{} + Manual merge of {} group(s)",
        target.grouping_explanation,
        source_voucher_ids.len()
    );
    target.validation_state = ValidationState::Pending;
    Ok(())
}

/// Reverts manual grouping changes back to the recorded pre-edit `GroupingSnapshot`.
#[must_use]
pub fn revert_grouping(snapshot: &GroupingSnapshot) -> Vec<CanonicalVoucher> {
    snapshot.vouchers.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use normalization::NormalizedField;
    use proptest::prelude::*;

    #[allow(clippy::too_many_arguments)]
    fn make_record(
        row_num: usize,
        vtype: &str,
        date: &str,
        party: &str,
        vnum: &str,
        ledger: &str,
        dr: Option<&str>,
        cr: Option<&str>,
    ) -> NormalizedRecord {
        let mut fields = BTreeMap::new();
        let mut ins = |t: TargetField, v: &str| {
            fields.insert(
                t,
                NormalizedField {
                    target: t,
                    value: v.to_owned(),
                    source_cell: None,
                },
            );
        };
        ins(TargetField::VoucherType, vtype);
        ins(TargetField::VoucherDate, date);
        ins(TargetField::PartyLedger, party);
        ins(TargetField::VoucherNumber, vnum);
        ins(TargetField::LedgerName, ledger);
        if let Some(d) = dr {
            ins(TargetField::DebitAmount, d);
        }
        if let Some(c) = cr {
            ins(TargetField::CreditAmount, c);
        }
        NormalizedRecord {
            source_row_id: SourceRowId::new(),
            row_number: row_num,
            sheet_name: "Sheet1".to_owned(),
            fields,
            diagnostics: vec![],
        }
    }

    #[test]
    fn repeated_invoice_number_for_different_parties_never_collapses_under_composite_key() {
        let co = CompanyId::new();
        let job = ImportJobId::new();
        let cur = CurrencyCode::inr();
        let rows = vec![
            make_record(
                2,
                "Purchase",
                "2026-03-25",
                "Vendor A",
                "101",
                "Vendor A",
                None,
                Some("500.00"),
            ),
            make_record(
                3,
                "Purchase",
                "2026-03-25",
                "Vendor A",
                "101",
                "Purchases",
                Some("500.00"),
                None,
            ),
            make_record(
                4,
                "Purchase",
                "2026-03-25",
                "Vendor B",
                "101",
                "Vendor B",
                None,
                Some("900.00"),
            ),
            make_record(
                5,
                "Purchase",
                "2026-03-25",
                "Vendor B",
                "101",
                "Purchases",
                Some("900.00"),
                None,
            ),
        ];

        let snap =
            group_normalized_records(co, job, &cur, &rows, &GroupingStrategy::default()).unwrap();
        assert_eq!(snap.vouchers.len(), 2);
        assert!(snap.vouchers[0].is_balanced().unwrap());
        assert!(snap.vouchers[1].is_balanced().unwrap());
    }

    #[test]
    fn manual_split_merge_and_revert_preserve_all_source_rows() {
        let co = CompanyId::new();
        let job = ImportJobId::new();
        let cur = CurrencyCode::inr();
        let rows = vec![
            make_record(
                2,
                "Sales",
                "2026-03-25",
                "Acme",
                "INV-1",
                "Acme",
                Some("100.00"),
                None,
            ),
            make_record(
                3,
                "Sales",
                "2026-03-25",
                "Acme",
                "INV-1",
                "Sales",
                None,
                Some("100.00"),
            ),
        ];
        let snap =
            group_normalized_records(co, job, &cur, &rows, &GroupingStrategy::default()).unwrap();
        let mut working = snap.vouchers.clone();
        let orig_id = working[0].id;
        let split_id =
            split_voucher_group(&mut working, orig_id, &[rows[1].source_row_id]).unwrap();
        assert_eq!(working.len(), 2);

        merge_voucher_groups(&mut working, orig_id, &[split_id]).unwrap();
        assert_eq!(working.len(), 1);
        assert_eq!(working[0].provenance.source_row_ids.len(), 2);

        let reverted = revert_grouping(&snap);
        assert_eq!(reverted.len(), 1);
        assert_eq!(reverted[0].entries.len(), 2);
    }

    proptest! {
        #[test]
        fn grouping_conserves_exact_source_row_count(n_groups in 1usize..15) {
            let co = CompanyId::new();
            let job = ImportJobId::new();
            let cur = CurrencyCode::inr();
            let mut rows = Vec::new();
            for g in 0..n_groups {
                let vnum = format!("INV-{g}");
                rows.push(make_record(g * 2 + 2, "Sales", "2026-03-25", "Party", &vnum, "Party", Some("100.00"), None));
                rows.push(make_record(g * 2 + 3, "Sales", "2026-03-25", "Party", &vnum, "Sales", None, Some("100.00")));
            }
            let snap = group_normalized_records(co, job, &cur, &rows, &GroupingStrategy::default()).unwrap();
            prop_assert_eq!(snap.vouchers.len(), n_groups);
            let total_rows: usize = snap.vouchers.iter().map(|v| v.provenance.source_row_ids.len()).sum();
            prop_assert_eq!(total_rows, rows.len());
        }
    }
}
