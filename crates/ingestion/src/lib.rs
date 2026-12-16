//! Safe, provenance-preserving spreadsheet ingestion for XLSX, XLS, CSV, and ODS.
//! Formulas are never executed; skipped, blank, merged, and malformed cells are reported explicitly.

pub mod inspector;
pub mod locale;
pub mod model;
pub mod reader;
pub mod security;

pub use inspector::inspect_workbook;
pub use locale::{
    excel_serial_to_date, parse_date_value, parse_decimal_value, DateLocale, NumberLocale,
};
pub use model::*;
pub use reader::read_worksheet_in_chunks;
pub use security::validate_and_identify_file;
