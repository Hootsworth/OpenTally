//! GSTR-1 preparation summaries (B2B, B2C, CDNR, HSN) and GSTR-2B purchase CSV reconciliation
//! using exact `Decimal` arithmetic.

use crate::sanitize_csv_cell;
use accounting::{CanonicalVoucher, VoucherType};
use chrono::NaiveDate;
use common::{AppError, Result, VoucherId};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gstr1B2bRow {
    pub voucher_id: VoucherId,
    pub voucher_number: String,
    pub voucher_date: NaiveDate,
    pub party_name: String,
    pub party_gstin: String,
    pub place_of_supply: Option<String>,
    pub reverse_charge: bool,
    #[serde(with = "rust_decimal::serde::str")]
    pub taxable_value: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub cgst: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub sgst: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub igst: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub cess: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub invoice_value: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gstr1B2cSummaryRow {
    pub place_of_supply: String,
    pub supply_type: String,
    pub voucher_count: usize,
    #[serde(with = "rust_decimal::serde::str")]
    pub taxable_value: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub cgst: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub sgst: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub igst: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub cess: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gstr1CdnrRow {
    pub voucher_id: VoucherId,
    pub note_type: String,
    pub note_number: String,
    pub note_date: NaiveDate,
    pub party_name: String,
    pub party_gstin: Option<String>,
    pub original_invoice_number: Option<String>,
    pub original_invoice_date: Option<NaiveDate>,
    #[serde(with = "rust_decimal::serde::str")]
    pub taxable_value: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub total_tax: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsnSummaryRow {
    pub hsn_sac: String,
    pub voucher_count: usize,
    #[serde(with = "rust_decimal::serde::str")]
    pub total_quantity: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub taxable_value: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub cgst: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub sgst: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub igst: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub cess: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gstr1Report {
    pub b2b: Vec<Gstr1B2bRow>,
    pub b2c_summary: Vec<Gstr1B2cSummaryRow>,
    pub cdnr: Vec<Gstr1CdnrRow>,
    pub hsn_summary: Vec<HsnSummaryRow>,
    #[serde(with = "rust_decimal::serde::str")]
    pub total_taxable: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub total_tax: Decimal,
}

impl Gstr1Report {
    /// Serializes `hsn_summary` to a formula-safe CSV string.
    pub fn to_hsn_csv(&self) -> Result<String> {
        let mut wtr = csv::Writer::from_writer(Vec::new());
        wtr.write_record([
            "HSN_SAC",
            "VoucherCount",
            "TotalQuantity",
            "TaxableValue",
            "CGST",
            "SGST",
            "IGST",
            "Cess",
        ])
        .map_err(|e| AppError::internal("ERR_HSN_CSV", e.to_string()))?;

        for row in &self.hsn_summary {
            wtr.write_record([
                &sanitize_csv_cell(&row.hsn_sac),
                &row.voucher_count.to_string(),
                &row.total_quantity.to_string(),
                &row.taxable_value.to_string(),
                &row.cgst.to_string(),
                &row.sgst.to_string(),
                &row.igst.to_string(),
                &row.cess.to_string(),
            ])
            .map_err(|e| AppError::internal("ERR_HSN_CSV_ROW", e.to_string()))?;
        }
        let buf = wtr
            .into_inner()
            .map_err(|e| AppError::internal("ERR_HSN_CSV_FLUSH", e.to_string()))?;
        String::from_utf8(buf).map_err(|e| AppError::internal("ERR_HSN_UTF8", e.to_string()))
    }
}

fn sum_tax_components(v: &CanonicalVoucher) -> (Decimal, Decimal, Decimal, Decimal, Decimal) {
    let mut taxable = Decimal::ZERO;
    let mut cgst = Decimal::ZERO;
    let mut sgst = Decimal::ZERO;
    let mut igst = Decimal::ZERO;
    let mut cess = Decimal::ZERO;
    for td in &v.tax_details {
        taxable += td.taxable_amount.amount();
        cgst += td.cgst_amount.amount();
        sgst += td.sgst_amount.amount();
        igst += td.igst_amount.amount();
        cess += td.cess_amount.amount();
    }
    if v.tax_details.is_empty() {
        taxable = v
            .total_debits()
            .map(|m| m.amount())
            .unwrap_or(Decimal::ZERO);
    }
    (taxable, cgst, sgst, igst, cess)
}

/// Builds a GSTR-1 preparation report (`B2B`, `B2C`, `CDNR`, `HSN`) from local canonical vouchers.
#[must_use]
pub fn build_gstr1_report(vouchers: &[CanonicalVoucher]) -> Gstr1Report {
    let mut b2b = Vec::new();
    let mut b2c_buckets: BTreeMap<(String, String), Gstr1B2cSummaryRow> = BTreeMap::new();
    let mut cdnr = Vec::new();
    let mut hsn_buckets: BTreeMap<String, HsnSummaryRow> = BTreeMap::new();
    let mut total_taxable = Decimal::ZERO;
    let mut total_tax = Decimal::ZERO;

    for v in vouchers {
        if !matches!(
            v.voucher_type,
            VoucherType::Sales | VoucherType::CreditNote | VoucherType::DebitNote
        ) {
            continue;
        }

        let (taxable, cgst, sgst, igst, cess) = sum_tax_components(v);
        let tax_sum = cgst + sgst + igst + cess;
        total_taxable += taxable;
        total_tax += tax_sum;

        let party_name = v
            .party_ledger
            .as_ref()
            .map(|p| p.ledger_name.clone())
            .unwrap_or_default();
        let first_td = v.tax_details.first();
        let party_gstin = first_td
            .and_then(|td| td.party_gstin.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_uppercase);
        let pos = first_td
            .and_then(|td| td.place_of_supply.clone())
            .filter(|s| !s.trim().is_empty());
        let reverse_charge = v.tax_details.iter().any(|td| td.reverse_charge);

        // HSN summary aggregation (per distinct HSN present or "UNSPECIFIED")
        let voucher_qty: Decimal = v.inventory_lines.iter().map(|i| i.quantity).sum();
        if v.tax_details.is_empty() {
            let entry = hsn_buckets
                .entry("UNSPECIFIED".to_owned())
                .or_insert_with(|| HsnSummaryRow {
                    hsn_sac: "UNSPECIFIED".to_owned(),
                    voucher_count: 0,
                    total_quantity: Decimal::ZERO,
                    taxable_value: Decimal::ZERO,
                    cgst: Decimal::ZERO,
                    sgst: Decimal::ZERO,
                    igst: Decimal::ZERO,
                    cess: Decimal::ZERO,
                });
            entry.voucher_count += 1;
            entry.total_quantity += voucher_qty;
            entry.taxable_value += taxable;
        } else {
            let mut counted_hsn = HashSet::new();
            for (idx, td) in v.tax_details.iter().enumerate() {
                let code = td
                    .hsn_sac
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("UNSPECIFIED")
                    .to_owned();
                let entry = hsn_buckets
                    .entry(code.clone())
                    .or_insert_with(|| HsnSummaryRow {
                        hsn_sac: code.clone(),
                        voucher_count: 0,
                        total_quantity: Decimal::ZERO,
                        taxable_value: Decimal::ZERO,
                        cgst: Decimal::ZERO,
                        sgst: Decimal::ZERO,
                        igst: Decimal::ZERO,
                        cess: Decimal::ZERO,
                    });
                if counted_hsn.insert(code) {
                    entry.voucher_count += 1;
                }
                if idx == 0 {
                    entry.total_quantity += voucher_qty;
                }
                entry.taxable_value += td.taxable_amount.amount();
                entry.cgst += td.cgst_amount.amount();
                entry.sgst += td.sgst_amount.amount();
                entry.igst += td.igst_amount.amount();
                entry.cess += td.cess_amount.amount();
            }
        }

        match v.voucher_type {
            VoucherType::Sales => {
                if let Some(gstin) = party_gstin {
                    b2b.push(Gstr1B2bRow {
                        voucher_id: v.id,
                        voucher_number: v.voucher_number.clone(),
                        voucher_date: v.voucher_date,
                        party_name,
                        party_gstin: gstin,
                        place_of_supply: pos,
                        reverse_charge,
                        taxable_value: taxable,
                        cgst,
                        sgst,
                        igst,
                        cess,
                        invoice_value: taxable + tax_sum,
                    });
                } else {
                    let pos_key = pos.unwrap_or_else(|| "Unspecified".to_owned());
                    let supply_key = first_td
                        .map(|td| td.supply_type.clone())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| "B2C".to_owned());
                    let bucket = b2c_buckets
                        .entry((pos_key.clone(), supply_key.clone()))
                        .or_insert_with(|| Gstr1B2cSummaryRow {
                            place_of_supply: pos_key,
                            supply_type: supply_key,
                            voucher_count: 0,
                            taxable_value: Decimal::ZERO,
                            cgst: Decimal::ZERO,
                            sgst: Decimal::ZERO,
                            igst: Decimal::ZERO,
                            cess: Decimal::ZERO,
                        });
                    bucket.voucher_count += 1;
                    bucket.taxable_value += taxable;
                    bucket.cgst += cgst;
                    bucket.sgst += sgst;
                    bucket.igst += igst;
                    bucket.cess += cess;
                }
            }
            VoucherType::CreditNote | VoucherType::DebitNote => {
                cdnr.push(Gstr1CdnrRow {
                    voucher_id: v.id,
                    note_type: v.voucher_type.as_str().to_owned(),
                    note_number: v.voucher_number.clone(),
                    note_date: v.voucher_date,
                    party_name,
                    party_gstin,
                    original_invoice_number: first_td
                        .and_then(|td| td.original_invoice_number.clone()),
                    original_invoice_date: first_td.and_then(|td| td.original_invoice_date),
                    taxable_value: taxable,
                    total_tax: tax_sum,
                });
            }
            _ => {}
        }
    }

    Gstr1Report {
        b2b,
        b2c_summary: b2c_buckets.into_values().collect(),
        cdnr,
        hsn_summary: hsn_buckets.into_values().collect(),
        total_taxable,
        total_tax,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gstr2bPurchaseRow {
    pub supplier_gstin: String,
    pub invoice_number: String,
    pub invoice_date: Option<NaiveDate>,
    #[serde(with = "rust_decimal::serde::str")]
    pub taxable_value: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub total_tax: Decimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gstr2bMatchStatus {
    Matched,
    TaxMismatch,
    MissingInBooks,
    MissingIn2b,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gstr2bDiffItem {
    pub status: Gstr2bMatchStatus,
    pub supplier_gstin: String,
    pub invoice_number: String,
    pub voucher_id: Option<VoucherId>,
    #[serde(default, with = "rust_decimal::serde::str_option")]
    pub books_taxable: Option<Decimal>,
    #[serde(default, with = "rust_decimal::serde::str_option")]
    pub portal_taxable: Option<Decimal>,
    #[serde(default, with = "rust_decimal::serde::str_option")]
    pub books_tax: Option<Decimal>,
    #[serde(default, with = "rust_decimal::serde::str_option")]
    pub portal_tax: Option<Decimal>,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gstr2bReconciliationReport {
    pub total_books_purchases: usize,
    pub total_portal_rows: usize,
    pub matched_count: usize,
    pub tax_mismatch_count: usize,
    pub missing_in_books_count: usize,
    pub missing_in_2b_count: usize,
    pub items: Vec<Gstr2bDiffItem>,
}

fn parse_dec_cell(s: &str) -> Decimal {
    let cleaned = s.trim().replace(',', "");
    if cleaned.is_empty() {
        Decimal::ZERO
    } else {
        cleaned.parse::<Decimal>().unwrap_or(Decimal::ZERO)
    }
}

fn parse_flexible_date(s: &str) -> Option<NaiveDate> {
    let t = s.trim();
    for fmt in ["%Y-%m-%d", "%d/%m/%Y", "%d-%m-%Y"] {
        if let Ok(d) = NaiveDate::parse_from_str(t, fmt) {
            return Some(d);
        }
    }
    None
}

fn find_col(headers: &[String], candidates: &[&str]) -> Option<usize> {
    headers.iter().position(|h| {
        let low = h
            .trim()
            .to_ascii_lowercase()
            .replace([' ', '_', '-', '/'], "");
        candidates.iter().any(|c| low == *c)
    })
}

/// Reconciles local `Purchase` vouchers against a GSTR-2B CSV export using `(Supplier GSTIN, Invoice Number)`
/// and exact `Decimal` tax values.
pub fn reconcile_gstr2b_csv(
    vouchers: &[CanonicalVoucher],
    csv_bytes: &[u8],
) -> Result<Gstr2bReconciliationReport> {
    let mut rdr = csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(csv_bytes);
    let headers: Vec<String> = rdr
        .headers()
        .map_err(|e| AppError::ingestion("ERR_GSTR2B_HEADER", e.to_string()))?
        .iter()
        .map(ToOwned::to_owned)
        .collect();

    let gstin_idx = find_col(&headers, &["gstin", "suppliergstin", "ctin"]).ok_or_else(|| {
        AppError::validation(
            "ERR_GSTR2B_COLUMNS",
            "GSTR-2B CSV must include a Supplier GSTIN column",
        )
    })?;
    let inv_idx = find_col(&headers, &["invoicenumber", "invno", "inum", "billnumber"])
        .ok_or_else(|| {
            AppError::validation(
                "ERR_GSTR2B_COLUMNS",
                "GSTR-2B CSV must include an InvoiceNumber column",
            )
        })?;
    let date_idx = find_col(&headers, &["invoicedate", "date", "idt"]);
    let taxable_idx = find_col(&headers, &["taxablevalue", "taxable", "txval"]);
    let cgst_idx = find_col(&headers, &["cgst", "camt"]);
    let sgst_idx = find_col(&headers, &["sgst", "samt"]);
    let igst_idx = find_col(&headers, &["igst", "iamt"]);
    let cess_idx = find_col(&headers, &["cess", "csamt"]);
    let total_tax_idx = find_col(&headers, &["totaltax", "tax"]);

    let mut portal_rows = Vec::new();
    for rec_res in rdr.records() {
        let rec = rec_res.map_err(|e| AppError::ingestion("ERR_GSTR2B_ROW", e.to_string()))?;
        let gstin = rec.get(gstin_idx).unwrap_or("").trim().to_ascii_uppercase();
        let inv = rec.get(inv_idx).unwrap_or("").trim().to_owned();
        if gstin.is_empty() && inv.is_empty() {
            continue;
        }
        let taxable = taxable_idx
            .and_then(|i| rec.get(i))
            .map(parse_dec_cell)
            .unwrap_or(Decimal::ZERO);
        let itemized_tax = cgst_idx
            .and_then(|i| rec.get(i))
            .map(parse_dec_cell)
            .unwrap_or(Decimal::ZERO)
            + sgst_idx
                .and_then(|i| rec.get(i))
                .map(parse_dec_cell)
                .unwrap_or(Decimal::ZERO)
            + igst_idx
                .and_then(|i| rec.get(i))
                .map(parse_dec_cell)
                .unwrap_or(Decimal::ZERO)
            + cess_idx
                .and_then(|i| rec.get(i))
                .map(parse_dec_cell)
                .unwrap_or(Decimal::ZERO);
        let total_tax = if itemized_tax.is_zero() {
            total_tax_idx
                .and_then(|i| rec.get(i))
                .map(parse_dec_cell)
                .unwrap_or(Decimal::ZERO)
        } else {
            itemized_tax
        };
        let invoice_date = date_idx
            .and_then(|i| rec.get(i))
            .and_then(parse_flexible_date);

        portal_rows.push(Gstr2bPurchaseRow {
            supplier_gstin: gstin,
            invoice_number: inv,
            invoice_date,
            taxable_value: taxable,
            total_tax,
        });
    }

    let purchases: Vec<&CanonicalVoucher> = vouchers
        .iter()
        .filter(|v| v.voucher_type == VoucherType::Purchase)
        .collect();

    let mut used_portal = HashSet::new();
    let mut items = Vec::new();
    let mut matched_count = 0usize;
    let mut tax_mismatch_count = 0usize;
    let mut missing_in_2b_count = 0usize;

    for v in &purchases {
        let books_gstin = v
            .tax_details
            .first()
            .and_then(|td| td.party_gstin.as_deref())
            .unwrap_or("")
            .trim()
            .to_ascii_uppercase();
        let inv_key = v.voucher_number.trim().to_ascii_lowercase();
        let (taxable, cgst, sgst, igst, cess) = sum_tax_components(v);
        let books_tax = cgst + sgst + igst + cess;

        let match_idx = portal_rows.iter().enumerate().position(|(idx, p)| {
            !used_portal.contains(&idx)
                && !inv_key.is_empty()
                && p.invoice_number.trim().to_ascii_lowercase() == inv_key
                && (books_gstin.is_empty() || p.supplier_gstin == books_gstin)
        });

        if let Some(p_idx) = match_idx {
            used_portal.insert(p_idx);
            let p = &portal_rows[p_idx];
            if books_tax == p.total_tax && taxable == p.taxable_value {
                matched_count += 1;
                items.push(Gstr2bDiffItem {
                    status: Gstr2bMatchStatus::Matched,
                    supplier_gstin: p.supplier_gstin.clone(),
                    invoice_number: v.voucher_number.clone(),
                    voucher_id: Some(v.id),
                    books_taxable: Some(taxable),
                    portal_taxable: Some(p.taxable_value),
                    books_tax: Some(books_tax),
                    portal_tax: Some(p.total_tax),
                    summary: format!(
                        "Matched {} (Taxable {taxable}, Tax {books_tax})",
                        v.voucher_number
                    ),
                });
            } else {
                tax_mismatch_count += 1;
                items.push(Gstr2bDiffItem {
                    status: Gstr2bMatchStatus::TaxMismatch,
                    supplier_gstin: p.supplier_gstin.clone(),
                    invoice_number: v.voucher_number.clone(),
                    voucher_id: Some(v.id),
                    books_taxable: Some(taxable),
                    portal_taxable: Some(p.taxable_value),
                    books_tax: Some(books_tax),
                    portal_tax: Some(p.total_tax),
                    summary: format!(
                        "Tax/Taxable mismatch on {}: Books ({taxable}/{books_tax}) vs GSTR-2B ({}/{})",
                        v.voucher_number, p.taxable_value, p.total_tax
                    ),
                });
            }
        } else {
            missing_in_2b_count += 1;
            items.push(Gstr2bDiffItem {
                status: Gstr2bMatchStatus::MissingIn2b,
                supplier_gstin: books_gstin,
                invoice_number: v.voucher_number.clone(),
                voucher_id: Some(v.id),
                books_taxable: Some(taxable),
                portal_taxable: None,
                books_tax: Some(books_tax),
                portal_tax: None,
                summary: format!(
                    "Purchase invoice {} in books but absent in GSTR-2B CSV",
                    v.voucher_number
                ),
            });
        }
    }

    let mut missing_in_books_count = 0usize;
    for (idx, p) in portal_rows.iter().enumerate() {
        if used_portal.contains(&idx) {
            continue;
        }
        missing_in_books_count += 1;
        items.push(Gstr2bDiffItem {
            status: Gstr2bMatchStatus::MissingInBooks,
            supplier_gstin: p.supplier_gstin.clone(),
            invoice_number: p.invoice_number.clone(),
            voucher_id: None,
            books_taxable: None,
            portal_taxable: Some(p.taxable_value),
            books_tax: None,
            portal_tax: Some(p.total_tax),
            summary: format!(
                "Invoice {} from {} present in GSTR-2B but missing in local Purchase batch",
                p.invoice_number, p.supplier_gstin
            ),
        });
    }

    Ok(Gstr2bReconciliationReport {
        total_books_purchases: purchases.len(),
        total_portal_rows: portal_rows.len(),
        matched_count,
        tax_mismatch_count,
        missing_in_books_count,
        missing_in_2b_count,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use accounting::{
        EntryDirection, LedgerReference, PostingState, TaxDetail, ValidationState, VoucherEntry,
        VoucherProvenance,
    };
    use common::{CompanyId, CurrencyCode, ImportJobId, Money, VoucherEntryId};

    fn sample_voucher(
        vt: VoucherType,
        num: &str,
        gstin: Option<&str>,
        hsn: Option<&str>,
        taxable: &str,
        igst: &str,
    ) -> CanonicalVoucher {
        let cur = CurrencyCode::inr();
        let tx = Money::parse_decimal_str(taxable, cur.clone()).unwrap();
        let ig = Money::parse_decimal_str(igst, cur.clone()).unwrap();
        let zero = Money::zero(cur.clone());
        let gross = Money::new(tx.amount() + ig.amount(), cur.clone()).unwrap();
        CanonicalVoucher {
            id: VoucherId::new(),
            company_id: CompanyId::new(),
            voucher_type: vt,
            voucher_number: num.to_owned(),
            reference: String::new(),
            voucher_date: NaiveDate::from_ymd_opt(2026, 4, 15).unwrap(),
            party_ledger: Some(LedgerReference::unresolved("Party Co")),
            narration: "GST test".to_owned(),
            currency: cur,
            entries: vec![
                VoucherEntry {
                    id: VoucherEntryId::new(),
                    ledger: LedgerReference::unresolved("Party Co"),
                    direction: EntryDirection::Debit,
                    amount: gross.clone(),
                    is_party_line: true,
                    bill_allocations: vec![],
                    cost_centre_allocations: vec![],
                    source_row_ids: vec![],
                },
                VoucherEntry {
                    id: VoucherEntryId::new(),
                    ledger: LedgerReference::unresolved("Goods"),
                    direction: EntryDirection::Credit,
                    amount: gross,
                    is_party_line: false,
                    bill_allocations: vec![],
                    cost_centre_allocations: vec![],
                    source_row_ids: vec![],
                },
            ],
            tax_details: vec![TaxDetail {
                tax_regime: "GST".to_owned(),
                supply_type: "InterState".to_owned(),
                taxable_amount: tx,
                cgst_amount: zero.clone(),
                sgst_amount: zero.clone(),
                igst_amount: ig,
                cess_amount: zero,
                hsn_sac: hsn.map(ToOwned::to_owned),
                party_gstin: gstin.map(ToOwned::to_owned),
                place_of_supply: Some("Karnataka".to_owned()),
                reverse_charge: false,
                original_invoice_number: None,
                original_invoice_date: None,
            }],
            inventory_lines: vec![],
            provenance: VoucherProvenance {
                import_job_id: ImportJobId::new(),
                worksheet_name: "Sheet1".to_owned(),
                source_row_ids: vec![],
                row_numbers: vec![2],
                cell_refs: vec![],
            },
            grouping_key: num.to_owned(),
            grouping_explanation: "Exact".to_owned(),
            validation_state: ValidationState::Valid,
            posting_state: PostingState::Unposted,
        }
    }

    #[test]
    fn builds_gstr1_and_reconciles_gstr2b() {
        let sales_b2b = sample_voucher(
            VoucherType::Sales,
            "SAL-1",
            Some("29AAPFU0939F1Z5"),
            Some("8471"),
            "10000.00",
            "1800.00",
        );
        let sales_b2c = sample_voucher(
            VoucherType::Sales,
            "SAL-2",
            None,
            Some("8471"),
            "5000.00",
            "900.00",
        );
        let cr_note = sample_voucher(
            VoucherType::CreditNote,
            "CN-1",
            Some("29AAPFU0939F1Z5"),
            Some("8471"),
            "1000.00",
            "180.00",
        );

        let g1 = build_gstr1_report(&[sales_b2b, sales_b2c, cr_note]);
        assert_eq!(g1.b2b.len(), 1);
        assert_eq!(g1.b2c_summary.len(), 1);
        assert_eq!(g1.cdnr.len(), 1);
        assert_eq!(g1.hsn_summary.len(), 1);
        assert_eq!(g1.total_taxable, Decimal::new(1600000, 2));
        assert_eq!(g1.total_tax, Decimal::new(288000, 2));
        assert!(g1.to_hsn_csv().unwrap().contains("8471,3"));

        let pur1 = sample_voucher(
            VoucherType::Purchase,
            "PUR-1",
            Some("27AAPFU0939F1Z2"),
            Some("8471"),
            "10000.00",
            "1800.00",
        );
        let pur2 = sample_voucher(
            VoucherType::Purchase,
            "PUR-2",
            Some("27AAPFU0939F1Z2"),
            Some("8471"),
            "2000.00",
            "360.00",
        );
        let pur3 = sample_voucher(
            VoucherType::Purchase,
            "PUR-3",
            Some("27AAPFU0939F1Z2"),
            Some("8471"),
            "1500.00",
            "270.00",
        );

        let csv_data = "\
Supplier GSTIN,InvoiceNumber,InvoiceDate,TaxableValue,CGST,SGST,IGST,Cess
27AAPFU0939F1Z2,PUR-1,2026-04-15,10000.00,0,0,1800.00,0
27AAPFU0939F1Z2,PUR-2,2026-04-15,2000.00,0,0,400.00,0
29AAPFU0939F1Z5,PUR-9,2026-04-16,3000.00,270,270,0,0
";
        let g2b = reconcile_gstr2b_csv(&[pur1, pur2, pur3], csv_data.as_bytes()).unwrap();
        assert_eq!(g2b.matched_count, 1);
        assert_eq!(g2b.tax_mismatch_count, 1);
        assert_eq!(g2b.missing_in_2b_count, 1);
        assert_eq!(g2b.missing_in_books_count, 1);
    }
}
