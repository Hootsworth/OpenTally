//! Explainable, reversible voucher grouping strategies over normalized records.

pub mod engine;
pub mod strategy;

pub use engine::{
    group_normalized_records, merge_voucher_groups, revert_grouping, split_voucher_group,
    GroupingSnapshot,
};
pub use strategy::{GroupingPredicate, GroupingRule, GroupingStrategy};
