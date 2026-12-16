use crate::bank::NarrationRule;
use crate::template::{MappingSpec, TargetField};
use common::{AppError, Result};
use ingestion::{DateLocale, NumberLocale};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PresetCategory {
    BankStatement,
    Marketplace,
    Billing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetColumnHint {
    pub target: TargetField,
    pub header_aliases: Vec<String>,
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappingPreset {
    pub id: String,
    pub name: String,
    pub category: PresetCategory,
    pub description: String,
    pub date_locale: DateLocale,
    pub number_locale: NumberLocale,
    pub default_voucher_type: Option<String>,
    pub grouping_strategy: String,
    pub column_hints: Vec<PresetColumnHint>,
    pub narration_rules: Vec<NarrationRule>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetMatch {
    pub preset: MappingPreset,
    pub matched_columns: Vec<(usize, TargetField)>,
    pub score_percent: u8,
}

/// Shareable portable mapping package (`.opentally-template.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortableTemplatePackage {
    pub schema_version: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub spec: MappingSpec,
    #[serde(default)]
    pub narration_rules: Vec<NarrationRule>,
}

pub fn serialize_portable_template(pkg: &PortableTemplatePackage) -> Result<String> {
    serde_json::to_string_pretty(pkg).map_err(|e| {
        AppError::validation(
            "ERR_TEMPLATE_SER",
            format!("Failed serializing template: {e}"),
        )
    })
}

pub fn parse_portable_template(raw_json: &str) -> Result<PortableTemplatePackage> {
    let pkg: PortableTemplatePackage = serde_json::from_str(raw_json).map_err(|e| {
        AppError::validation(
            "ERR_TEMPLATE_PARSE",
            format!("Invalid .opentally-template.json file: {e}"),
        )
    })?;
    if pkg.schema_version.trim() != "1.0" {
        return Err(AppError::validation(
            "ERR_TEMPLATE_SCHEMA",
            format!(
                "Unsupported portable template schema_version '{}' (expected '1.0')",
                pkg.schema_version
            ),
        ));
    }
    if pkg.name.trim().is_empty() || pkg.spec.field_mappings.is_empty() {
        return Err(AppError::validation(
            "ERR_TEMPLATE_EMPTY",
            "Portable template must include a name and at least one field mapping",
        ));
    }
    Ok(pkg)
}

fn hint(target: TargetField, aliases: &[&str], required: bool) -> PresetColumnHint {
    PresetColumnHint {
        target,
        header_aliases: aliases.iter().map(|s| (*s).to_owned()).collect(),
        required,
    }
}

/// Built-in presets for Indian banks, e-commerce marketplaces, and SaaS/billing exports.
#[must_use]
pub fn builtin_presets() -> Vec<MappingPreset> {
    let std_bank_rules = crate::bank::default_bank_narration_rules();
    vec![
        MappingPreset {
            id: "hdfc-bank".to_owned(),
            name: "HDFC Bank Statement".to_owned(),
            category: PresetCategory::BankStatement,
            description: "HDFC NetBanking CSV/XLS with Date, Narration, Withdrawal Amt., Deposit Amt., Closing Balance".to_owned(),
            date_locale: DateLocale::Dmy,
            number_locale: NumberLocale::DotDecimal,
            default_voucher_type: Some("Payment".to_owned()),
            grouping_strategy: "ManualPerRow".to_owned(),
            column_hints: vec![
                hint(TargetField::VoucherDate, &["Date", "Txn Date", "Transaction Date"], true),
                hint(TargetField::Narration, &["Narration", "Description", "Particulars"], true),
                hint(TargetField::Reference, &["Chq./Ref.No.", "Chq / Ref No", "Ref No", "Reference"], false),
                hint(TargetField::DebitAmount, &["Withdrawal Amt.", "Withdrawal Amt", "Debit", "Dr"], false),
                hint(TargetField::CreditAmount, &["Deposit Amt.", "Deposit Amt", "Credit", "Cr"], false),
                hint(TargetField::RunningBalance, &["Closing Balance", "Balance"], false),
            ],
            narration_rules: std_bank_rules.clone(),
        },
        MappingPreset {
            id: "icici-bank".to_owned(),
            name: "ICICI Bank Statement".to_owned(),
            category: PresetCategory::BankStatement,
            description: "ICICI corporate/retail export with Transaction Date, Transaction Remarks, Withdrawal Amount (INR), Deposit Amount (INR)".to_owned(),
            date_locale: DateLocale::Dmy,
            number_locale: NumberLocale::DotDecimal,
            default_voucher_type: Some("Payment".to_owned()),
            grouping_strategy: "ManualPerRow".to_owned(),
            column_hints: vec![
                hint(TargetField::VoucherDate, &["Transaction Date", "Value Date", "Date"], true),
                hint(TargetField::Narration, &["Transaction Remarks", "Remarks", "Particulars"], true),
                hint(TargetField::Reference, &["Cheque Number", "Cheque No", "Ref No"], false),
                hint(TargetField::DebitAmount, &["Withdrawal Amount (INR )", "Withdrawal Amount(INR)", "Withdrawal Amount", "Debit Amount"], false),
                hint(TargetField::CreditAmount, &["Deposit Amount (INR )", "Deposit Amount(INR)", "Deposit Amount", "Credit Amount"], false),
                hint(TargetField::RunningBalance, &["Balance (INR )", "Balance (INR)", "Balance"], false),
            ],
            narration_rules: std_bank_rules.clone(),
        },
        MappingPreset {
            id: "sbi-bank".to_owned(),
            name: "SBI Bank Statement".to_owned(),
            category: PresetCategory::BankStatement,
            description: "State Bank of India CSV/XLS with Txn Date, Description, Ref No./Cheque No., Debit, Credit, Balance".to_owned(),
            date_locale: DateLocale::Dmy,
            number_locale: NumberLocale::DotDecimal,
            default_voucher_type: Some("Payment".to_owned()),
            grouping_strategy: "ManualPerRow".to_owned(),
            column_hints: vec![
                hint(TargetField::VoucherDate, &["Txn Date", "Value Date", "Date"], true),
                hint(TargetField::Narration, &["Description", "Narration", "Details"], true),
                hint(TargetField::Reference, &["Ref No./Cheque No.", "Ref No", "Cheque No"], false),
                hint(TargetField::DebitAmount, &["Debit", "Debit Amt", "Withdrawal"], false),
                hint(TargetField::CreditAmount, &["Credit", "Credit Amt", "Deposit"], false),
                hint(TargetField::RunningBalance, &["Balance", "Closing Balance"], false),
            ],
            narration_rules: std_bank_rules.clone(),
        },
        MappingPreset {
            id: "axis-bank".to_owned(),
            name: "Axis Bank Statement".to_owned(),
            category: PresetCategory::BankStatement,
            description: "Axis Bank statement with Tran Date, CHQNO, PARTICULARS, DR, CR, BAL".to_owned(),
            date_locale: DateLocale::Dmy,
            number_locale: NumberLocale::DotDecimal,
            default_voucher_type: Some("Payment".to_owned()),
            grouping_strategy: "ManualPerRow".to_owned(),
            column_hints: vec![
                hint(TargetField::VoucherDate, &["Tran Date", "Transaction Date", "Date"], true),
                hint(TargetField::Narration, &["PARTICULARS", "Particulars", "Narration"], true),
                hint(TargetField::Reference, &["CHQNO", "Chq No", "Reference"], false),
                hint(TargetField::DebitAmount, &["DR", "Debit", "Debit Amount"], false),
                hint(TargetField::CreditAmount, &["CR", "Credit", "Credit Amount"], false),
                hint(TargetField::RunningBalance, &["BAL", "Balance"], false),
            ],
            narration_rules: std_bank_rules.clone(),
        },
        MappingPreset {
            id: "kotak-bank".to_owned(),
            name: "Kotak Mahindra Bank Statement".to_owned(),
            category: PresetCategory::BankStatement,
            description: "Kotak statement supporting both split Debit/Credit and single Dr/Cr indicator formats".to_owned(),
            date_locale: DateLocale::Dmy,
            number_locale: NumberLocale::DotDecimal,
            default_voucher_type: Some("Payment".to_owned()),
            grouping_strategy: "ManualPerRow".to_owned(),
            column_hints: vec![
                hint(TargetField::VoucherDate, &["Transaction Date", "Date"], true),
                hint(TargetField::Narration, &["Description", "Narration"], true),
                hint(TargetField::Reference, &["Chq / Ref No", "Reference No"], false),
                hint(TargetField::Amount, &["Amount", "Transaction Amount"], false),
                hint(TargetField::DrCrIndicator, &["Dr / Cr", "Dr/Cr", "Type"], false),
                hint(TargetField::DebitAmount, &["Debit", "Withdrawal"], false),
                hint(TargetField::CreditAmount, &["Credit", "Deposit"], false),
                hint(TargetField::RunningBalance, &["Balance"], false),
            ],
            narration_rules: std_bank_rules,
        },
        MappingPreset {
            id: "amazon-settlement".to_owned(),
            name: "Amazon India Seller MTR / Settlement".to_owned(),
            category: PresetCategory::Marketplace,
            description: "Amazon India B2B/B2C tax report with Invoice Number, Invoice Date, Ship To State, HSN, Taxable Value, CGST/SGST/IGST".to_owned(),
            date_locale: DateLocale::IsoFirst,
            number_locale: NumberLocale::DotDecimal,
            default_voucher_type: Some("Sales".to_owned()),
            grouping_strategy: "CompositeKey".to_owned(),
            column_hints: vec![
                hint(TargetField::VoucherNumber, &["Invoice Number", "Order Id", "Order ID"], true),
                hint(TargetField::VoucherDate, &["Invoice Date", "Order Date", "posted-date"], true),
                hint(TargetField::PartyLedger, &["Customer Bill To Name", "Buyer Name", "Customer Name"], false),
                hint(TargetField::PlaceOfSupply, &["Ship To State", "Place of Supply"], false),
                hint(TargetField::PartyGstin, &["Customer Bill To Gstid", "Buyer GSTIN"], false),
                hint(TargetField::HsnSac, &["Hsn/sac", "HSN Code", "HSN"], false),
                hint(TargetField::TaxableAmount, &["Tax Exclusive Gross", "Taxable Value", "Principal"], false),
                hint(TargetField::CgstAmount, &["Cgst Tax", "CGST Amount", "CGST"], false),
                hint(TargetField::SgstAmount, &["Sgst Tax", "SGST Amount", "SGST"], false),
                hint(TargetField::IgstAmount, &["Igst Tax", "IGST Amount", "IGST"], false),
                hint(TargetField::StockItemName, &["Sku", "SKU", "Item Description"], false),
                hint(TargetField::Quantity, &["Quantity", "Qty"], false),
                hint(TargetField::Amount, &["Invoice Amount", "Item Gross", "Amount"], true),
            ],
            narration_rules: vec![],
        },
        MappingPreset {
            id: "flipkart-settlement".to_owned(),
            name: "Flipkart Seller Tax & Settlement".to_owned(),
            category: PresetCategory::Marketplace,
            description: "Flipkart GST & settlement export with Order ID, Order Date, Buyer GSTIN, HSN Code, Taxable Value".to_owned(),
            date_locale: DateLocale::IsoFirst,
            number_locale: NumberLocale::DotDecimal,
            default_voucher_type: Some("Sales".to_owned()),
            grouping_strategy: "CompositeKey".to_owned(),
            column_hints: vec![
                hint(TargetField::VoucherNumber, &["Buyer Invoice ID", "Order ID", "Order Item ID"], true),
                hint(TargetField::VoucherDate, &["Buyer Invoice Date", "Order Date"], true),
                hint(TargetField::PlaceOfSupply, &["Customer's Delivery State", "Delivery State"], false),
                hint(TargetField::HsnSac, &["HSN Code", "HSN"], false),
                hint(TargetField::TaxableAmount, &["Taxable Value", "Gross Value"], false),
                hint(TargetField::CgstAmount, &["CGST Amount", "CGST"], false),
                hint(TargetField::SgstAmount, &["SGST Amount", "SGST"], false),
                hint(TargetField::IgstAmount, &["IGST Amount", "IGST"], false),
                hint(TargetField::Amount, &["Buyer Invoice Amount", "Settlement Value", "Total"], true),
            ],
            narration_rules: vec![],
        },
        MappingPreset {
            id: "razorpay-settlement".to_owned(),
            name: "Razorpay Payments / Settlement CSV".to_owned(),
            category: PresetCategory::Marketplace,
            description: "Razorpay settlements with payment id, created_at, amount, entity/method, order_id".to_owned(),
            date_locale: DateLocale::Dmy,
            number_locale: NumberLocale::DotDecimal,
            default_voucher_type: Some("Receipt".to_owned()),
            grouping_strategy: "ExactKey".to_owned(),
            column_hints: vec![
                hint(TargetField::VoucherNumber, &["entity_id", "payment_id", "id"], true),
                hint(TargetField::VoucherDate, &["created_at", "settled_at", "Date"], true),
                hint(TargetField::Reference, &["order_id", "settlement_utr"], false),
                hint(TargetField::PartyLedger, &["email", "customer_name", "contact"], false),
                hint(TargetField::CreditAmount, &["amount", "credit"], false),
                hint(TargetField::DebitAmount, &["fee", "tax", "debit"], false),
                hint(TargetField::Narration, &["notes", "description", "method"], false),
            ],
            narration_rules: vec![],
        },
        MappingPreset {
            id: "shopify-orders".to_owned(),
            name: "Shopify Orders Export".to_owned(),
            category: PresetCategory::Marketplace,
            description: "Shopify Orders CSV with Name (#order), Paid at / Created at, Billing Name, Subtotal, Taxes, Total".to_owned(),
            date_locale: DateLocale::IsoFirst,
            number_locale: NumberLocale::DotDecimal,
            default_voucher_type: Some("Sales".to_owned()),
            grouping_strategy: "CompositeKey".to_owned(),
            column_hints: vec![
                hint(TargetField::VoucherNumber, &["Name", "Order Name"], true),
                hint(TargetField::VoucherDate, &["Paid at", "Created at"], true),
                hint(TargetField::PartyLedger, &["Billing Name", "Email"], false),
                hint(TargetField::PlaceOfSupply, &["Shipping Province Name", "Shipping Province"], false),
                hint(TargetField::StockItemName, &["Lineitem name"], false),
                hint(TargetField::Quantity, &["Lineitem quantity"], false),
                hint(TargetField::Rate, &["Lineitem price"], false),
                hint(TargetField::TaxableAmount, &["Subtotal"], false),
                hint(TargetField::Amount, &["Total"], true),
            ],
            narration_rules: vec![],
        },
        MappingPreset {
            id: "zoho-books-invoices".to_owned(),
            name: "Zoho Books Invoice / Bill CSV".to_owned(),
            category: PresetCategory::Billing,
            description: "Zoho Books CSV export with Invoice Date, Invoice Number, Customer Name, GSTIN, Item Name, Quantity, Rate, Item Total".to_owned(),
            date_locale: DateLocale::IsoFirst,
            number_locale: NumberLocale::DotDecimal,
            default_voucher_type: Some("Sales".to_owned()),
            grouping_strategy: "CompositeKey".to_owned(),
            column_hints: vec![
                hint(TargetField::VoucherDate, &["Invoice Date", "Bill Date", "Date"], true),
                hint(TargetField::VoucherNumber, &["Invoice Number", "Bill Number"], true),
                hint(TargetField::PartyLedger, &["Customer Name", "Vendor Name"], true),
                hint(TargetField::PartyGstin, &["GST Identification Number (GSTIN)", "GSTIN"], false),
                hint(TargetField::PlaceOfSupply, &["Place of Supply"], false),
                hint(TargetField::StockItemName, &["Item Name"], false),
                hint(TargetField::HsnSac, &["HSN/SAC", "HSN"], false),
                hint(TargetField::Quantity, &["Quantity"], false),
                hint(TargetField::Rate, &["Item Price", "Rate"], false),
                hint(TargetField::DiscountPercent, &["Discount", "Discount(%)"], false),
                hint(TargetField::TaxableAmount, &["SubTotal", "Taxable Amount"], false),
                hint(TargetField::Amount, &["Item Total", "Total"], false),
            ],
            narration_rules: vec![],
        },
    ]
}

fn norm_header(s: &str) -> String {
    s.trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Scores every built-in preset against spreadsheet `headers` and computes matched column mappings.
#[must_use]
pub fn match_presets_against_headers(headers: &[String]) -> Vec<PresetMatch> {
    let norm_hdrs: Vec<String> = headers.iter().map(|h| norm_header(h)).collect();
    let mut matches: Vec<PresetMatch> = builtin_presets()
        .into_iter()
        .map(|preset| {
            let mut matched_columns = Vec::new();
            let mut used_indices = Vec::new();
            for h in &preset.column_hints {
                let found = h.header_aliases.iter().find_map(|alias| {
                    let target_norm = norm_header(alias);
                    norm_hdrs.iter().enumerate().find_map(|(idx, col_norm)| {
                        if !used_indices.contains(&idx) && *col_norm == target_norm {
                            Some(idx)
                        } else {
                            None
                        }
                    })
                });
                if let Some(col_idx) = found {
                    used_indices.push(col_idx);
                    matched_columns.push((col_idx, h.target));
                }
            }
            let total = preset.column_hints.len().max(1);
            let score_percent = ((matched_columns.len() * 100) / total).min(100) as u8;
            PresetMatch {
                preset,
                matched_columns,
                score_percent,
            }
        })
        .collect();

    matches.sort_by(|a, b| {
        b.score_percent
            .cmp(&a.score_percent)
            .then_with(|| b.matched_columns.len().cmp(&a.matched_columns.len()))
            .then_with(|| a.preset.name.cmp(&b.preset.name))
    });
    matches
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template::{FieldMapping, FieldSource};

    #[test]
    fn matches_hdfc_and_amazon_headers_cleanly() {
        let hdfc_headers = vec![
            "Date".to_owned(),
            "Narration".to_owned(),
            "Chq./Ref.No.".to_owned(),
            "Withdrawal Amt.".to_owned(),
            "Deposit Amt.".to_owned(),
            "Closing Balance".to_owned(),
        ];
        let ranked = match_presets_against_headers(&hdfc_headers);
        assert_eq!(ranked[0].preset.id, "hdfc-bank");
        assert_eq!(ranked[0].score_percent, 100);
        assert_eq!(ranked[0].matched_columns.len(), 6);

        let amazon_headers = vec![
            "Invoice Number".to_owned(),
            "Invoice Date".to_owned(),
            "Ship To State".to_owned(),
            "Hsn/sac".to_owned(),
            "Tax Exclusive Gross".to_owned(),
            "Cgst Tax".to_owned(),
            "Sgst Tax".to_owned(),
            "Invoice Amount".to_owned(),
        ];
        let ranked_az = match_presets_against_headers(&amazon_headers);
        assert_eq!(ranked_az[0].preset.id, "amazon-settlement");
        assert!(ranked_az[0].matched_columns.len() >= 8);
    }

    #[test]
    fn portable_template_roundtrips_and_rejects_bad_schema_version() {
        let pkg = PortableTemplatePackage {
            schema_version: "1.0".to_owned(),
            name: "Custom HDFC Template".to_owned(),
            description: "Shareable bank mapping".to_owned(),
            category: "BankStatement".to_owned(),
            spec: MappingSpec {
                worksheet_name: "Sheet1".to_owned(),
                header_row_1based: Some(1),
                headerless: false,
                date_locale: DateLocale::Dmy,
                number_locale: NumberLocale::DotDecimal,
                default_currency: "INR".to_owned(),
                default_voucher_type: Some("Payment".to_owned()),
                voucher_type_rules: vec![],
                field_mappings: vec![FieldMapping {
                    target: TargetField::VoucherDate,
                    source: FieldSource::Column {
                        col_index: 0,
                        col_name: "Date".to_owned(),
                    },
                    transforms: vec![],
                    default_value: None,
                    required: true,
                }],
                grouping_strategy: "ManualPerRow".to_owned(),
                grouping_keys: vec![],
            },
            narration_rules: crate::bank::default_bank_narration_rules(),
        };

        let json = serialize_portable_template(&pkg).unwrap();
        let decoded = parse_portable_template(&json).unwrap();
        assert_eq!(decoded.name, "Custom HDFC Template");
        assert_eq!(decoded.narration_rules.len(), 6);

        let bad = json.replace("\"1.0\"", "\"9.9\"");
        assert_eq!(
            parse_portable_template(&bad).unwrap_err().code(),
            "ERR_TEMPLATE_SCHEMA"
        );
    }
}
