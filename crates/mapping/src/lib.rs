//! Versioned mapping templates and constrained, deterministic field transformations.
//! Arbitrary user code or script evaluation is strictly prohibited.

pub mod bank;
pub mod presets;
pub mod template;
pub mod transform;

pub use bank::{
    default_bank_narration_rules, evaluate_narration_rules, verify_bank_running_balances,
    NarrationMatchKind, NarrationMatchResult, NarrationRule, RunningBalanceDiscrepancy,
};
pub use presets::{
    builtin_presets, match_presets_against_headers, parse_portable_template,
    serialize_portable_template, MappingPreset, PortableTemplatePackage, PresetCategory,
    PresetColumnHint, PresetMatch,
};
pub use template::{FieldMapping, FieldSource, MappingSpec, TargetField, VoucherTypeRule};
pub use transform::{apply_transforms, TransformStep};
