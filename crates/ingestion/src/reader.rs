use crate::model::{
    CellDiagnostic, CellValue, FileFormat, IngestionReport, ParsedRow, RowStatus, SourceCellRef,
};
use crate::security::validate_and_identify_file;
use calamine::{open_workbook_auto, Data, Reader};
use common::{AppError, Result};
use rust_decimal::Decimal;
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::str::FromStr;

/// Converts a `calamine::Data` value into `CellValue` without executing formulas or losing decimal precision.
#[must_use]
pub fn data_to_cell_value(data: &Data) -> CellValue {
    match data {
        Data::Empty => CellValue::Empty,
        Data::String(s) => {
            if s.trim().is_empty() {
                CellValue::Empty
            } else {
                CellValue::Text(s.clone())
            }
        }
        Data::Int(i) => CellValue::Integer(*i),
        Data::Float(f) => {
            // Convert using Ryu shortest round-trip string representation to Decimal
            if !f.is_finite() {
                return CellValue::Unsupported(format!("Non-finite numeric value: {f}"));
            }
            let s = f.to_string();
            match Decimal::from_str(&s) {
                Ok(d) => CellValue::DecimalStr(d.normalize().to_string()),
                Err(_) => CellValue::Unsupported(format!("Unparseable numeric cell: {s}")),
            }
        }
        Data::Bool(b) => CellValue::Boolean(*b),
        Data::DateTime(dt) => {
            let (y, m, d, _, _, _, _) = dt.to_ymd_hms_milli();
            if let Some(naive) =
                chrono::NaiveDate::from_ymd_opt(i32::from(y), u32::from(m), u32::from(d))
            {
                CellValue::DateIso(naive.format("%Y-%m-%d").to_string())
            } else {
                CellValue::Unsupported(format!("Invalid Excel date serial: {}", dt.as_f64()))
            }
        }
        Data::DateTimeIso(s) => CellValue::DateTimeIso(s.clone()),
        Data::DurationIso(s) => CellValue::Text(s.clone()),
        Data::Error(err) => CellValue::ErrorCell(format!("{err:?}")),
    }
}

/// Streams/chunks worksheet rows to `on_chunk` without dropping empty or malformed rows silently.
pub fn read_worksheet_in_chunks<F>(
    path: impl AsRef<Path>,
    sheet_name: &str,
    header_row_1based: Option<usize>,
    chunk_size: usize,
    mut on_chunk: F,
) -> Result<IngestionReport>
where
    F: FnMut(&[ParsedRow]) -> Result<()>,
{
    let chunk_size = chunk_size.max(1);
    let (canonical, format, _, _) = validate_and_identify_file(path)?;

    match format {
        FileFormat::Csv => read_csv_in_chunks(
            &canonical,
            sheet_name,
            header_row_1based,
            chunk_size,
            &mut on_chunk,
        ),
        FileFormat::Xlsx | FileFormat::Xls | FileFormat::Ods => read_calamine_in_chunks(
            &canonical,
            sheet_name,
            header_row_1based,
            chunk_size,
            &mut on_chunk,
        ),
    }
}

fn read_csv_in_chunks<F>(
    path: &Path,
    sheet_name: &str,
    header_row_1based: Option<usize>,
    chunk_size: usize,
    on_chunk: &mut F,
) -> Result<IngestionReport>
where
    F: FnMut(&[ParsedRow]) -> Result<()>,
{
    let file = File::open(path)
        .map_err(|e| AppError::ingestion("ERR_CSV_OPEN", format!("Failed to open CSV: {e}")))?;
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(BufReader::new(file));

    let mut report = IngestionReport::default();
    let mut buffer: Vec<ParsedRow> = Vec::with_capacity(chunk_size);
    let mut expected_cols: Option<usize> = None;

    for (idx, result) in rdr.records().enumerate() {
        let row_number = idx + 1;
        report.total_rows += 1;

        match result {
            Err(e) => {
                report.malformed_rows += 1;
                let diag = CellDiagnostic {
                    cell_ref: SourceCellRef::new(sheet_name, row_number, 1),
                    code: "ING_MALFORMED_CSV_ROW".to_owned(),
                    message: format!("Malformed CSV row {row_number}: {e}"),
                };
                report.diagnostics.push(diag.clone());
                buffer.push(ParsedRow {
                    row_number,
                    status: RowStatus::Malformed,
                    cells: Vec::new(),
                    diagnostics: vec![diag],
                });
            }
            Ok(record) => {
                if header_row_1based == Some(row_number)
                    || (expected_cols.is_none() && header_row_1based.is_none())
                {
                    expected_cols = Some(record.len());
                }

                let cells: Vec<CellValue> = record
                    .iter()
                    .map(|raw| {
                        let trimmed = raw.trim();
                        if trimmed.is_empty() {
                            CellValue::Empty
                        } else {
                            CellValue::Text(trimmed.to_owned())
                        }
                    })
                    .collect();

                let is_blank = cells.iter().all(CellValue::is_empty);
                let mut diags = Vec::new();
                if let Some(exp) = expected_cols {
                    if !is_blank && cells.len() != exp {
                        diags.push(CellDiagnostic {
                            cell_ref: SourceCellRef::new(sheet_name, row_number, 1),
                            code: "ING_COL_COUNT_MISMATCH".to_owned(),
                            message: format!(
                                "Row {row_number} has {} columns, expected {exp}",
                                cells.len()
                            ),
                        });
                    }
                }

                let status = if header_row_1based == Some(row_number) {
                    RowStatus::Header
                } else if is_blank {
                    report.blank_rows += 1;
                    RowStatus::Blank
                } else if !diags.is_empty() {
                    report.malformed_rows += 1;
                    report.diagnostics.extend(diags.clone());
                    RowStatus::Malformed
                } else {
                    report.data_rows += 1;
                    RowStatus::Data
                };

                buffer.push(ParsedRow {
                    row_number,
                    status,
                    cells,
                    diagnostics: diags,
                });
            }
        }

        if buffer.len() >= chunk_size {
            on_chunk(&buffer)?;
            buffer.clear();
        }
    }

    if !buffer.is_empty() {
        on_chunk(&buffer)?;
    }

    Ok(report)
}

fn read_calamine_in_chunks<F>(
    path: &Path,
    sheet_name: &str,
    header_row_1based: Option<usize>,
    chunk_size: usize,
    on_chunk: &mut F,
) -> Result<IngestionReport>
where
    F: FnMut(&[ParsedRow]) -> Result<()>,
{
    let mut workbook = open_workbook_auto(path)
        .map_err(|e| AppError::ingestion("ERR_WB_OPEN", format!("Failed to open workbook: {e}")))?;

    let range = workbook.worksheet_range(sheet_name).map_err(|e| {
        AppError::ingestion(
            "ERR_WB_SHEET",
            format!("Failed to read worksheet '{sheet_name}': {e}"),
        )
    })?;

    // Collect formula strings without executing them
    let mut formula_map: HashMap<(usize, usize), String> = HashMap::new();
    if let Ok(formulas) = workbook.worksheet_formula(sheet_name) {
        for (r, c, f) in formulas.used_cells() {
            if !f.trim().is_empty() {
                formula_map.insert((r, c), f.clone());
            }
        }
    }

    let (total_rows, total_cols) = range.get_size();
    let mut report = IngestionReport::default();
    let mut buffer: Vec<ParsedRow> = Vec::with_capacity(chunk_size);

    for r in 0..total_rows {
        let row_number = r + 1;
        report.total_rows += 1;

        let mut cells = Vec::with_capacity(total_cols);
        let mut row_diags = Vec::new();

        for c in 0..total_cols {
            let mut val = range
                .get((r, c))
                .map(data_to_cell_value)
                .unwrap_or(CellValue::Empty);

            if let Some(formula) = formula_map.get(&(r, c)) {
                report.formula_cells += 1;
                if val.is_empty() {
                    report.formula_no_cache_cells += 1;
                    row_diags.push(CellDiagnostic {
                        cell_ref: SourceCellRef::new(sheet_name, row_number, c + 1),
                        code: "ING_FORMULA_NO_CACHE".to_owned(),
                        message: "Formula cell has no cached value and formulas are never executed"
                            .to_owned(),
                    });
                    val = CellValue::FormulaNoCache {
                        formula: formula.clone(),
                    };
                } else {
                    val = CellValue::FormulaCached {
                        formula: formula.clone(),
                        cached: Box::new(val),
                    };
                }
            }

            if let CellValue::ErrorCell(err_msg) = &val {
                row_diags.push(CellDiagnostic {
                    cell_ref: SourceCellRef::new(sheet_name, row_number, c + 1),
                    code: "ING_CELL_ERROR".to_owned(),
                    message: format!("Spreadsheet error value: {err_msg}"),
                });
            } else if let CellValue::Unsupported(msg) = &val {
                row_diags.push(CellDiagnostic {
                    cell_ref: SourceCellRef::new(sheet_name, row_number, c + 1),
                    code: "ING_CELL_UNSUPPORTED".to_owned(),
                    message: msg.clone(),
                });
            }

            cells.push(val);
        }

        let is_blank = cells.iter().all(CellValue::is_empty);
        let status = if header_row_1based == Some(row_number) {
            RowStatus::Header
        } else if is_blank {
            report.blank_rows += 1;
            RowStatus::Blank
        } else if !row_diags.is_empty()
            && row_diags
                .iter()
                .any(|d| d.code == "ING_CELL_ERROR" || d.code == "ING_CELL_UNSUPPORTED")
        {
            report.malformed_rows += 1;
            report.diagnostics.extend(row_diags.clone());
            RowStatus::Malformed
        } else {
            if !row_diags.is_empty() {
                report.diagnostics.extend(row_diags.clone());
            }
            report.data_rows += 1;
            RowStatus::Data
        };

        buffer.push(ParsedRow {
            row_number,
            status,
            cells,
            diagnostics: row_diags,
        });

        if buffer.len() >= chunk_size {
            on_chunk(&buffer)?;
            buffer.clear();
        }
    }

    if !buffer.is_empty() {
        on_chunk(&buffer)?;
    }

    Ok(report)
}
