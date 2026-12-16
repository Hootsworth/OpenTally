//! Official Tally XML adapter (Tally.ERP 9 6.x through TallyPrime 7.x).
//! Generates validated Tally XML envelopes, parses `<IMPORTRESULT>` / `<RESPONSE>` safely (XXE-immune),
//! and serializes writes per target company over configured HTTP endpoints.

pub mod adapter;
pub mod error_translator;
pub mod parser;
pub mod serializer;
pub mod transport;

pub use adapter::TallyXmlAdapter;
pub use error_translator::{translate_line_error, translate_line_errors, TranslatedTallyError};
pub use parser::{
    decode_tally_bytes, parse_companies_xml, parse_daybook_vouchers_xml, parse_import_response_xml,
    parse_masters_xml, TallyDayBookVoucher,
};
pub use serializer::{
    build_list_companies_xml, build_list_ledgers_xml, build_verify_vouchers_xml,
    serialize_masters_xml, serialize_vouchers_xml, validate_well_formed_xml,
};
