use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileFormat {
    Xlsx,
    Xls,
    Csv,
    Ods,
}

impl FileFormat {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Xlsx => "XLSX",
            Self::Xls => "XLS",
            Self::Csv => "CSV",
            Self::Ods => "ODS",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceCellRef {
    pub sheet_name: String,
    /// 1-based row index in the original worksheet.
    pub row_number: usize,
    /// 1-based column index in the original worksheet.
    pub col_index: usize,
    /// Spreadsheet A1 coordinate (e.g. `"C14"`).
    pub a1_ref: String,
}

impl SourceCellRef {
    #[must_use]
    pub fn new(sheet_name: impl Into<String>, row_number: usize, col_index: usize) -> Self {
        Self {
            sheet_name: sheet_name.into(),
            row_number,
            col_index,
            a1_ref: format!("{}{}", col_index_to_letters(col_index), row_number),
        }
    }
}

#[must_use]
pub fn col_index_to_letters(mut col: usize) -> String {
    if col == 0 {
        return "?".to_owned();
    }
    let mut chars = Vec::new();
    while col > 0 {
        let rem = (col - 1) % 26;
        chars.push((b'A' + rem as u8) as char);
        col = (col - 1) / 26;
    }
    chars.into_iter().rev().collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CellValue {
    Empty,
    Text(String),
    Integer(i64),
    /// Exact decimal text parsed without floating-point rounding drift.
    DecimalStr(String),
    Boolean(bool),
    DateIso(String),
    DateTimeIso(String),
    /// Formula cell whose cached value was read without executing the formula.
    FormulaCached {
        formula: String,
        cached: Box<CellValue>,
    },
    /// Formula cell with no cached value available.
    FormulaNoCache {
        formula: String,
    },
    ErrorCell(String),
    Unsupported(String),
}

impl CellValue {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    /// Extracts a display/normalization string without ever executing formulas.
    #[must_use]
    pub fn as_display_string(&self) -> Option<String> {
        match self {
            Self::Empty | Self::FormulaNoCache { .. } | Self::Unsupported(_) => None,
            Self::Text(s) => Some(s.clone()),
            Self::Integer(i) => Some(i.to_string()),
            Self::DecimalStr(d) => Some(d.clone()),
            Self::Boolean(b) => Some(if *b { "true" } else { "false" }.to_owned()),
            Self::DateIso(d) | Self::DateTimeIso(d) | Self::ErrorCell(d) => Some(d.clone()),
            Self::FormulaCached { cached, .. } => cached.as_display_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RowStatus {
    Data,
    Blank,
    Header,
    Malformed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellDiagnostic {
    pub cell_ref: SourceCellRef,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedRow {
    pub row_number: usize,
    pub status: RowStatus,
    pub cells: Vec<CellValue>,
    pub diagnostics: Vec<CellDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaderCandidate {
    pub row_number: usize,
    pub headers: Vec<String>,
    pub score: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorksheetSummary {
    pub sheet_name: String,
    pub sheet_index: usize,
    pub total_rows: usize,
    pub total_cols: usize,
    pub detected_header_row: Option<usize>,
    pub header_candidates: Vec<HeaderCandidate>,
    pub merged_regions: Vec<String>,
    pub preview_headers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkbookInspection {
    pub file_name: String,
    pub canonical_path: String,
    pub format: FileFormat,
    pub sha256: String,
    pub byte_size: u64,
    pub worksheets: Vec<WorksheetSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct IngestionReport {
    pub total_rows: usize,
    pub data_rows: usize,
    pub blank_rows: usize,
    pub malformed_rows: usize,
    pub formula_cells: usize,
    pub formula_no_cache_cells: usize,
    pub merged_regions_count: usize,
    pub diagnostics: Vec<CellDiagnostic>,
}
