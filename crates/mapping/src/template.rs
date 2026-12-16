use crate::transform::TransformStep;
use ingestion::{DateLocale, NumberLocale};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TargetField {
    VoucherType,
    VoucherDate,
    VoucherNumber,
    Reference,
    PartyLedger,
    LedgerName,
    Narration,
    DebitAmount,
    CreditAmount,
    Amount,
    DrCrIndicator,
    Currency,
    BillName,
    BillType,
    BillCreditPeriod,
    CostCentre,
    CostCategory,
    TaxableAmount,
    CgstAmount,
    SgstAmount,
    IgstAmount,
    CessAmount,
    HsnSac,
    PartyGstin,
    PlaceOfSupply,
    ReverseCharge,
    OriginalInvoiceNumber,
    OriginalInvoiceDate,
    StockItemName,
    UnitName,
    Quantity,
    Rate,
    DiscountPercent,
    BatchName,
    MfgDate,
    ExpiryDate,
    GodownName,
    RunningBalance,
    GroupingKeyOverride,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldSource {
    /// 0-based column index into `ParsedRow::cells`, plus human-readable column header.
    Column { col_index: usize, col_name: String },
    /// Constant literal value across all rows.
    Constant(String),
    /// Multi-column safe calculation (no arbitrary eval).
    Calculated {
        inputs: Vec<FieldSource>,
        steps: Vec<TransformStep>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldMapping {
    pub target: TargetField,
    pub source: FieldSource,
    #[serde(default)]
    pub transforms: Vec<TransformStep>,
    #[serde(default)]
    pub default_value: Option<String>,
    #[serde(default)]
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoucherTypeRule {
    pub match_field: TargetField,
    pub equals_ignore_case: String,
    pub voucher_type: String,
}

/// Complete serializable specification stored inside `mapping_template_versions.spec_json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappingSpec {
    pub worksheet_name: String,
    pub header_row_1based: Option<usize>,
    pub headerless: bool,
    pub date_locale: DateLocale,
    pub number_locale: NumberLocale,
    pub default_currency: String,
    pub default_voucher_type: Option<String>,
    #[serde(default)]
    pub voucher_type_rules: Vec<VoucherTypeRule>,
    pub field_mappings: Vec<FieldMapping>,
    #[serde(default = "default_grouping_strategy")]
    pub grouping_strategy: String,
    #[serde(default)]
    pub grouping_keys: Vec<TargetField>,
}

fn default_grouping_strategy() -> String {
    "CompositeKey".to_owned()
}
