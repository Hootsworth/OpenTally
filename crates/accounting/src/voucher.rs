use chrono::NaiveDate;
use common::{
    CompanyId, CurrencyCode, ImportJobId, MasterId, Money, SourceRowId, VoucherEntryId, VoucherId,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum VoucherType {
    Sales,
    Purchase,
    Payment,
    Receipt,
    Journal,
    Contra,
    DebitNote,
    CreditNote,
}

impl VoucherType {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sales => "Sales",
            Self::Purchase => "Purchase",
            Self::Payment => "Payment",
            Self::Receipt => "Receipt",
            Self::Journal => "Journal",
            Self::Contra => "Contra",
            Self::DebitNote => "Debit Note",
            Self::CreditNote => "Credit Note",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "sales" | "sale" | "tax invoice" => Some(Self::Sales),
            "purchase" | "purchases" => Some(Self::Purchase),
            "payment" | "payments" => Some(Self::Payment),
            "receipt" | "receipts" => Some(Self::Receipt),
            "journal" | "jv" => Some(Self::Journal),
            "contra" => Some(Self::Contra),
            "debit note" | "debit_note" | "debitnote" | "dn" => Some(Self::DebitNote),
            "credit note" | "credit_note" | "creditnote" | "cn" => Some(Self::CreditNote),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EntryDirection {
    Debit,
    Credit,
}

impl EntryDirection {
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Debit => Self::Credit,
            Self::Credit => Self::Debit,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MasterMatchStatus {
    #[default]
    Unresolved,
    Exact,
    FuzzyApproved,
    ManuallySelected,
    ProposedCreation,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerReference {
    pub ledger_name: String,
    pub master_id: Option<MasterId>,
    pub match_status: MasterMatchStatus,
}

impl LedgerReference {
    #[must_use]
    pub fn unresolved(name: impl Into<String>) -> Self {
        Self {
            ledger_name: name.into(),
            master_id: None,
            match_status: MasterMatchStatus::Unresolved,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BillRefType {
    NewRef,
    AgstRef,
    Advance,
    OnAccount,
}

impl BillRefType {
    #[must_use]
    pub const fn as_tally_str(self) -> &'static str {
        match self {
            Self::NewRef => "New Ref",
            Self::AgstRef => "Agst Ref",
            Self::Advance => "Advance",
            Self::OnAccount => "On Account",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BillAllocation {
    pub bill_type: BillRefType,
    pub bill_name: String,
    pub amount: Money,
    pub credit_period: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostCentreAllocation {
    pub category_name: String,
    pub cost_centre_name: String,
    pub amount: Money,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxDetail {
    pub tax_regime: String,
    pub supply_type: String,
    pub taxable_amount: Money,
    pub cgst_amount: Money,
    pub sgst_amount: Money,
    pub igst_amount: Money,
    pub cess_amount: Money,
    pub hsn_sac: Option<String>,
    #[serde(default)]
    pub party_gstin: Option<String>,
    #[serde(default)]
    pub place_of_supply: Option<String>,
    #[serde(default)]
    pub reverse_charge: bool,
    #[serde(default)]
    pub original_invoice_number: Option<String>,
    #[serde(default)]
    pub original_invoice_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryLine {
    pub stock_item_name: String,
    pub godown_name: Option<String>,
    pub unit_name: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub quantity: Decimal,
    pub rate: Money,
    pub amount: Money,
    #[serde(default, with = "rust_decimal::serde::str_option")]
    pub discount_percent: Option<Decimal>,
    #[serde(default)]
    pub batch_name: Option<String>,
    #[serde(default)]
    pub mfg_date: Option<NaiveDate>,
    #[serde(default)]
    pub expiry_date: Option<NaiveDate>,
    #[serde(default)]
    pub ledger_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoucherEntry {
    pub id: VoucherEntryId,
    pub ledger: LedgerReference,
    pub direction: EntryDirection,
    pub amount: Money,
    pub is_party_line: bool,
    pub bill_allocations: Vec<BillAllocation>,
    pub cost_centre_allocations: Vec<CostCentreAllocation>,
    pub source_row_ids: Vec<SourceRowId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoucherProvenance {
    pub import_job_id: ImportJobId,
    pub worksheet_name: String,
    pub source_row_ids: Vec<SourceRowId>,
    pub row_numbers: Vec<usize>,
    pub cell_refs: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ValidationState {
    #[default]
    Pending,
    HasErrors,
    HasWarningsOnly,
    Valid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PostingState {
    #[default]
    Unposted,
    Queued,
    Posted,
    PartiallyPosted,
    OutcomeUncertain,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalVoucher {
    pub id: VoucherId,
    pub company_id: CompanyId,
    pub voucher_type: VoucherType,
    pub voucher_number: String,
    pub reference: String,
    pub voucher_date: NaiveDate,
    pub party_ledger: Option<LedgerReference>,
    pub narration: String,
    pub currency: CurrencyCode,
    pub entries: Vec<VoucherEntry>,
    pub tax_details: Vec<TaxDetail>,
    pub inventory_lines: Vec<InventoryLine>,
    pub provenance: VoucherProvenance,
    pub grouping_key: String,
    pub grouping_explanation: String,
    pub validation_state: ValidationState,
    pub posting_state: PostingState,
}

impl CanonicalVoucher {
    pub fn total_debits(&self) -> common::Result<Money> {
        self.sum_direction(EntryDirection::Debit)
    }

    pub fn total_credits(&self) -> common::Result<Money> {
        self.sum_direction(EntryDirection::Credit)
    }

    fn sum_direction(&self, dir: EntryDirection) -> common::Result<Money> {
        let mut total = Money::zero(self.currency.clone());
        for entry in self.entries.iter().filter(|e| e.direction == dir) {
            total = total.checked_add(&entry.amount)?;
        }
        Ok(total)
    }

    pub fn is_balanced(&self) -> common::Result<bool> {
        let dr = self.total_debits()?;
        let cr = self.total_credits()?;
        Ok(dr == cr && !dr.is_zero())
    }

    /// Produces an explicit reversing voucher (never deletes original voucher/batch).
    #[must_use]
    pub fn build_reversal(&self, reversal_date: NaiveDate, reversal_ref: String) -> Self {
        let entries = self
            .entries
            .iter()
            .map(|e| VoucherEntry {
                id: VoucherEntryId::new(),
                ledger: e.ledger.clone(),
                direction: e.direction.opposite(),
                amount: e.amount.clone(),
                is_party_line: e.is_party_line,
                bill_allocations: e.bill_allocations.clone(),
                cost_centre_allocations: e.cost_centre_allocations.clone(),
                source_row_ids: e.source_row_ids.clone(),
            })
            .collect();

        Self {
            id: VoucherId::new(),
            company_id: self.company_id,
            voucher_type: VoucherType::Journal,
            voucher_number: format!("REV-{}", self.voucher_number),
            reference: reversal_ref,
            voucher_date: reversal_date,
            party_ledger: self.party_ledger.clone(),
            narration: format!(
                "Reversal of {} {} dated {}",
                self.voucher_type.as_str(),
                self.voucher_number,
                self.voucher_date
            ),
            currency: self.currency.clone(),
            entries,
            tax_details: self.tax_details.clone(),
            inventory_lines: Vec::new(),
            provenance: self.provenance.clone(),
            grouping_key: format!("REV::{}", self.id),
            grouping_explanation: format!("Explicit reversal of voucher {}", self.id),
            validation_state: ValidationState::Pending,
            posting_state: PostingState::Unposted,
        }
    }
}
