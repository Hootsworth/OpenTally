use crate::model::{
    col_index_to_letters, CellValue, FileFormat, HeaderCandidate, WorkbookInspection,
    WorksheetSummary,
};
use crate::reader::data_to_cell_value;
use crate::security::validate_and_identify_file;
use calamine::{open_workbook_auto, Reader};
use common::{AppError, Result};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// Inspects a spreadsheet or CSV file safely without executing formulas.
pub fn inspect_workbook(path: impl AsRef<Path>) -> Result<WorkbookInspection> {
    let (canonical, format, sha256, byte_size) = validate_and_identify_file(path)?;
    let file_name = canonical
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_owned();

    let worksheets = match format {
        FileFormat::Csv => inspect_csv(&canonical, &file_name)?,
        FileFormat::Xlsx | FileFormat::Xls | FileFormat::Ods => inspect_calamine(&canonical)?,
    };

    Ok(WorkbookInspection {
        file_name,
        canonical_path: canonical.to_string_lossy().into_owned(),
        format,
        sha256,
        byte_size,
        worksheets,
    })
}

fn inspect_csv(path: &Path, sheet_name: &str) -> Result<Vec<WorksheetSummary>> {
    let file = File::open(path)
        .map_err(|e| AppError::ingestion("ERR_CSV_OPEN", format!("Cannot open CSV: {e}")))?;
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(BufReader::new(file));

    let mut sample_rows: Vec<Vec<CellValue>> = Vec::new();
    let mut total_rows = 0usize;
    let mut max_cols = 0usize;

    for record_res in rdr.records() {
        total_rows += 1;
        if let Ok(record) = record_res {
            max_cols = max_cols.max(record.len());
            if sample_rows.len() < 15 {
                let cells = record
                    .iter()
                    .map(|s| {
                        let t = s.trim();
                        if t.is_empty() {
                            CellValue::Empty
                        } else {
                            CellValue::Text(t.to_owned())
                        }
                    })
                    .collect();
                sample_rows.push(cells);
            }
        }
    }

    let candidates = detect_header_candidates(&sample_rows);
    let detected = candidates.first().map(|c| c.row_number);
    let preview_headers = candidates
        .first()
        .map(|c| c.headers.clone())
        .unwrap_or_else(|| default_col_headers(max_cols));

    Ok(vec![WorksheetSummary {
        sheet_name: sheet_name.to_owned(),
        sheet_index: 0,
        total_rows,
        total_cols: max_cols,
        detected_header_row: detected,
        header_candidates: candidates,
        merged_regions: Vec::new(),
        preview_headers,
    }])
}

fn inspect_calamine(path: &Path) -> Result<Vec<WorksheetSummary>> {
    let mut workbook = open_workbook_auto(path).map_err(|e| {
        AppError::ingestion("ERR_WORKBOOK_OPEN", format!("Failed to open workbook: {e}"))
    })?;
    let sheet_names = workbook.sheet_names();
    let mut summaries = Vec::with_capacity(sheet_names.len());

    for (idx, name) in sheet_names.into_iter().enumerate() {
        let range = workbook.worksheet_range(&name).map_err(|e| {
            AppError::ingestion(
                "ERR_SHEET_RANGE",
                format!("Failed reading worksheet '{name}': {e}"),
            )
        })?;
        let (total_rows, total_cols) = range.get_size();
        let mut sample_rows: Vec<Vec<CellValue>> = Vec::new();
        for r in 0..total_rows.min(15) {
            let mut row_cells = Vec::with_capacity(total_cols);
            for c in 0..total_cols {
                let cell = range
                    .get((r, c))
                    .map(data_to_cell_value)
                    .unwrap_or(CellValue::Empty);
                row_cells.push(cell);
            }
            sample_rows.push(row_cells);
        }

        let candidates = detect_header_candidates(&sample_rows);
        let detected = candidates.first().map(|c| c.row_number);
        let preview_headers = candidates
            .first()
            .map(|c| c.headers.clone())
            .unwrap_or_else(|| default_col_headers(total_cols));

        summaries.push(WorksheetSummary {
            sheet_name: name,
            sheet_index: idx,
            total_rows,
            total_cols,
            detected_header_row: detected,
            header_candidates: candidates,
            merged_regions: Vec::new(),
            preview_headers,
        });
    }
    Ok(summaries)
}

#[must_use]
pub fn default_col_headers(cols: usize) -> Vec<String> {
    (1..=cols)
        .map(|i| format!("Col_{}", col_index_to_letters(i)))
        .collect()
}

/// Scores early rows to suggest likely header rows (user always confirms).
#[must_use]
pub fn detect_header_candidates(sample_rows: &[Vec<CellValue>]) -> Vec<HeaderCandidate> {
    let mut out = Vec::new();
    for (idx, row) in sample_rows.iter().enumerate() {
        let mut non_empty_text = 0u32;
        let mut non_empty_total = 0u32;
        let mut headers = Vec::with_capacity(row.len());
        for (c_idx, cell) in row.iter().enumerate() {
            match cell {
                CellValue::Empty => {
                    headers.push(format!("Col_{}", col_index_to_letters(c_idx + 1)));
                }
                CellValue::Text(s) if !s.trim().is_empty() => {
                    non_empty_text += 1;
                    non_empty_total += 1;
                    headers.push(s.trim().to_owned());
                }
                other => {
                    non_empty_total += 1;
                    headers.push(
                        other
                            .as_display_string()
                            .unwrap_or_else(|| format!("Col_{}", col_index_to_letters(c_idx + 1))),
                    );
                }
            }
        }
        if non_empty_total == 0 {
            continue;
        }
        let score = non_empty_text * 10 + non_empty_total;
        out.push(HeaderCandidate {
            row_number: idx + 1,
            headers,
            score,
        });
    }
    out.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.row_number.cmp(&b.row_number))
    });
    out.truncate(3);
    out
}
