use mapping::TargetField;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GroupingPredicate {
    Equals { field: TargetField, value: String },
    NotEmpty { field: TargetField },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupingRule {
    pub rule_id: String,
    pub description: String,
    pub predicate: GroupingPredicate,
    pub key_fields: Vec<TargetField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GroupingStrategy {
    /// Groups rows sharing an identical single field value (scoped by company_id).
    ExactKey { field: TargetField },
    /// Groups rows sharing all configured composite key fields (safe default includes type, date, party, number).
    CompositeKey { fields: Vec<TargetField> },
    /// Starts a new voucher whenever any anchor field is populated; subsequent rows attach to it.
    Sequential { anchor_fields: Vec<TargetField> },
    /// Evaluates ordered rules to select grouping key fields per row.
    RuleBased {
        rules: Vec<GroupingRule>,
        fallback_fields: Vec<TargetField>,
    },
    /// Every row starts as its own voucher group for explicit manual merging.
    ManualPerRow,
}

impl Default for GroupingStrategy {
    fn default() -> Self {
        Self::CompositeKey {
            fields: vec![
                TargetField::VoucherType,
                TargetField::VoucherDate,
                TargetField::PartyLedger,
                TargetField::VoucherNumber,
            ],
        }
    }
}
