use common::{CompanyId, MasterId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MasterKind {
    Group,
    Ledger,
    VoucherType,
    CostCategory,
    CostCentre,
    UnitOfMeasure,
    StockGroup,
    StockItem,
    Godown,
    TaxLedger,
}

impl MasterKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Group => "Group",
            Self::Ledger => "Ledger",
            Self::VoucherType => "VoucherType",
            Self::CostCategory => "CostCategory",
            Self::CostCentre => "CostCentre",
            Self::UnitOfMeasure => "UnitOfMeasure",
            Self::StockGroup => "StockGroup",
            Self::StockItem => "StockItem",
            Self::Godown => "Godown",
            Self::TaxLedger => "TaxLedger",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "group" => Some(Self::Group),
            "ledger" => Some(Self::Ledger),
            "vouchertype" | "voucher_type" | "voucher type" => Some(Self::VoucherType),
            "costcategory" | "cost_category" | "cost category" => Some(Self::CostCategory),
            "costcentre" | "cost_centre" | "cost centre" => Some(Self::CostCentre),
            "unit" | "unitofmeasure" | "unit_of_measure" | "unit of measure" => {
                Some(Self::UnitOfMeasure)
            }
            "stockgroup" | "stock_group" | "stock group" => Some(Self::StockGroup),
            "stockitem" | "stock_item" | "stock item" => Some(Self::StockItem),
            "godown" | "location" => Some(Self::Godown),
            "taxledger" | "tax_ledger" | "tax ledger" => Some(Self::TaxLedger),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MasterSource {
    TallySnapshot,
    UserList,
    ProposedCreation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasterEntity {
    pub id: MasterId,
    pub company_id: CompanyId,
    pub kind: MasterKind,
    pub name: String,
    pub parent_name: Option<String>,
    pub source: MasterSource,
}
