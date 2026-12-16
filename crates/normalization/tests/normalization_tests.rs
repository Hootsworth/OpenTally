use common::SourceRowId;
use ingestion::{inspect_workbook, read_worksheet_in_chunks, DateLocale, NumberLocale, RowStatus};
use mapping::{FieldMapping, FieldSource, MappingSpec, TargetField};
use normalization::normalize_rows;
use tempfile::TempDir;

#[test]
fn csv_ingestion_and_normalization_preserves_provenance_and_reports_blank_and_malformed_rows() {
    let dir = TempDir::new().unwrap();
    let csv_path = dir.path().join("sales.csv");
    std::fs::write(
        &csv_path,
        "Date,VoucherNo,Party,Ledger,DrCr,Amount\n\
         25/03/2026,INV-001,Acme Traders,Acme Traders,Dr,\"1,180.00\"\n\
         ,,,,,\n\
         25/03/2026,INV-001,Acme Traders,Sales A/c,Cr\n\
         bad-date,INV-002,Beta Corp,Beta Corp,Dr,500.00\n",
    )
    .unwrap();

    let inspection = inspect_workbook(&csv_path).unwrap();
    assert_eq!(inspection.worksheets.len(), 1);
    assert_eq!(inspection.worksheets[0].detected_header_row, Some(1));

    let mut rows = Vec::new();
    let report = read_worksheet_in_chunks(
        &csv_path,
        &inspection.worksheets[0].sheet_name,
        Some(1),
        2,
        |chunk| {
            rows.extend_from_slice(chunk);
            Ok(())
        },
    )
    .unwrap();

    assert_eq!(report.total_rows, 5);
    assert_eq!(report.blank_rows, 1);
    assert_eq!(report.malformed_rows, 1);
    assert_eq!(report.data_rows, 2);
    assert_eq!(rows[0].status, RowStatus::Header);
    assert_eq!(rows[2].status, RowStatus::Blank);
    assert_eq!(rows[3].status, RowStatus::Malformed);

    let spec = MappingSpec {
        worksheet_name: inspection.worksheets[0].sheet_name.clone(),
        header_row_1based: Some(1),
        headerless: false,
        date_locale: DateLocale::Dmy,
        number_locale: NumberLocale::DotDecimal,
        default_currency: "INR".to_owned(),
        default_voucher_type: Some("Sales".to_owned()),
        voucher_type_rules: vec![],
        field_mappings: vec![
            FieldMapping {
                target: TargetField::VoucherDate,
                source: FieldSource::Column {
                    col_index: 0,
                    col_name: "Date".to_owned(),
                },
                transforms: vec![],
                default_value: None,
                required: true,
            },
            FieldMapping {
                target: TargetField::VoucherNumber,
                source: FieldSource::Column {
                    col_index: 1,
                    col_name: "VoucherNo".to_owned(),
                },
                transforms: vec![],
                default_value: None,
                required: true,
            },
            FieldMapping {
                target: TargetField::Amount,
                source: FieldSource::Column {
                    col_index: 5,
                    col_name: "Amount".to_owned(),
                },
                transforms: vec![],
                default_value: None,
                required: true,
            },
        ],
        grouping_strategy: "CompositeKey".to_owned(),
        grouping_keys: vec![],
    };

    let keyed: Vec<_> = rows.into_iter().map(|r| (SourceRowId::new(), r)).collect();
    let normalized = normalize_rows(&spec.worksheet_name, &keyed, &spec);
    assert_eq!(normalized.len(), 2);
    assert_eq!(
        normalized[0].get(TargetField::VoucherDate),
        Some("2026-03-25")
    );
    assert_eq!(normalized[0].get(TargetField::Amount), Some("1180.00"));
    assert_eq!(
        normalized[0]
            .cell_ref(TargetField::Amount)
            .map(|c| c.a1_ref.as_str()),
        Some("F2")
    );
    assert!(!normalized[1].diagnostics.is_empty());
    assert_eq!(normalized[1].diagnostics[0].code, "ERR_DATE_PARSE");
}
