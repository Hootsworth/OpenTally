//! Versioned mapping templates and constrained, deterministic field transformations.
//! Arbitrary user code or script evaluation is strictly prohibited.

pub mod template;
pub mod transform;

pub use template::{FieldMapping, FieldSource, MappingSpec, TargetField, VoucherTypeRule};
pub use transform::{apply_transforms, TransformStep};
