use accounting::{
    CanonicalVoucher, EntryDirection, LedgerReference, VoucherEntry, VoucherProvenance, VoucherType,
};
use chrono::NaiveDate;
use common::{CompanyId, CurrencyCode, ImportJobId, Money, VoucherEntryId, VoucherId};
use tally_adapter::ResponseOutcomeKind;
use tally_xml::{parse_import_response_xml, serialize_vouchers_xml, validate_well_formed_xml};

#[test]
fn voucher_xml_follows_tally_deemed_positive_and_sign_rules_and_escapes_special_chars() {
    let cur = CurrencyCode::inr();
    let v = CanonicalVoucher {
        id: VoucherId::new(),
        company_id: CompanyId::new(),
        voucher_type: VoucherType::Payment,
        voucher_number: "101".to_owned(),
        reference: "REF&01".to_owned(),
        voucher_date: NaiveDate::from_ymd_opt(2026, 10, 2).unwrap(),
        party_ledger: Some(LedgerReference::unresolved("Office & Rent")),
        narration: "Rent <Oct> & Utilities".to_owned(),
        currency: cur.clone(),
        entries: vec![
            VoucherEntry {
                id: VoucherEntryId::new(),
                ledger: LedgerReference::unresolved("Office & Rent"),
                direction: EntryDirection::Debit,
                amount: Money::parse_decimal_str("25000.00", cur.clone()).unwrap(),
                is_party_line: true,
                bill_allocations: vec![],
                cost_centre_allocations: vec![],
                source_row_ids: vec![],
            },
            VoucherEntry {
                id: VoucherEntryId::new(),
                ledger: LedgerReference::unresolved("HDFC Bank"),
                direction: EntryDirection::Credit,
                amount: Money::parse_decimal_str("25000.00", cur).unwrap(),
                is_party_line: false,
                bill_allocations: vec![],
                cost_centre_allocations: vec![],
                source_row_ids: vec![],
            },
        ],
        tax_details: vec![],
        inventory_lines: vec![],
        provenance: VoucherProvenance {
            import_job_id: ImportJobId::new(),
            worksheet_name: "Sheet1".to_owned(),
            source_row_ids: vec![],
            row_numbers: vec![2],
            cell_refs: vec![],
        },
        grouping_key: "101".to_owned(),
        grouping_explanation: "Exact".to_owned(),
        validation_state: Default::default(),
        posting_state: Default::default(),
    };

    let xml = serialize_vouchers_xml("Acme & Co", &[v]).unwrap();
    validate_well_formed_xml(&xml).unwrap();
    assert!(xml.contains("<TALLYREQUEST>Import Data</TALLYREQUEST>"));
    assert!(xml.contains("<REPORTNAME>Vouchers</REPORTNAME>"));
    assert!(xml.contains("<SVCURRENTCOMPANY>Acme &amp; Co</SVCURRENTCOMPANY>"));
    assert!(xml.contains("<DATE>20261002</DATE>"));
    assert!(xml.contains("<ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE>"));
    assert!(xml.contains("<AMOUNT>-25000.00</AMOUNT>"));
    assert!(xml.contains("<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>"));
    assert!(xml.contains("<AMOUNT>25000.00</AMOUNT>"));
}

#[test]
fn parses_importresult_legacy_response_utf16_truncated_and_blocks_xxe() {
    let ok_bytes = include_bytes!("../../../fixtures/tally-responses/importresult_success.xml");
    let ok = parse_import_response_xml(ok_bytes, Some(200)).unwrap();
    assert_eq!(ok.outcome_kind, ResponseOutcomeKind::Clear);
    assert_eq!(ok.created, 2);
    assert_eq!(ok.last_vch_id.as_deref(), Some("1024"));

    let partial_bytes =
        include_bytes!("../../../fixtures/tally-responses/legacy_response_partial_error.xml");
    let partial = parse_import_response_xml(partial_bytes, Some(200)).unwrap();
    assert_eq!(partial.outcome_kind, ResponseOutcomeKind::PartialOrErrors);
    assert_eq!(partial.created, 1);
    assert_eq!(partial.ignored, 1);
    assert_eq!(partial.errors, 1);
    assert_eq!(partial.line_errors.len(), 1);

    // Truncated XML even with HTTP 200 MUST be marked Uncertain
    let trunc_bytes = include_bytes!("../../../fixtures/tally-responses/truncated_uncertain.xml");
    let trunc = parse_import_response_xml(trunc_bytes, Some(200)).unwrap();
    assert_eq!(trunc.outcome_kind, ResponseOutcomeKind::Uncertain);

    // UTF-16LE BOM decoding
    let ok_str = std::str::from_utf8(ok_bytes).unwrap();
    let mut utf16 = vec![0xFFu8, 0xFEu8];
    for u in ok_str.encode_utf16() {
        utf16.extend_from_slice(&u.to_le_bytes());
    }
    let decoded_ok = parse_import_response_xml(&utf16, Some(200)).unwrap();
    assert_eq!(decoded_ok.outcome_kind, ResponseOutcomeKind::Clear);
    assert_eq!(decoded_ok.created, 2);

    // XXE rejection
    let xxe = b"<?xml version=\"1.0\"?><!DOCTYPE foo [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]><RESPONSE><CREATED>1</CREATED></RESPONSE>";
    let err = parse_import_response_xml(xxe, Some(200)).unwrap_err();
    assert_eq!(err.code(), "ERR_XML_XXE_FORBIDDEN");
}
