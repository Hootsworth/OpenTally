//! Applies a versioned mapping specification to parsed rows, emitting typed
//! normalized records with exact cell-level source provenance and explicit errors.

use common::SourceRowId;
use ingestion::{
    parse_date_value, parse_decimal_value, CellValue, ParsedRow, RowStatus, SourceCellRef,
};
use mapping::{apply_transforms, FieldSource, MappingSpec, TargetField};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedField {
    pub target: TargetField,
    pub value: String,
    pub source_cell: Option<SourceCellRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizationDiagnostic {
    pub row_number: usize,
    pub cell_ref: Option<SourceCellRef>,
    pub target_field: TargetField,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedRecord {
    pub source_row_id: SourceRowId,
    pub row_number: usize,
    pub sheet_name: String,
    pub fields: BTreeMap<TargetField, NormalizedField>,
    pub diagnostics: Vec<NormalizationDiagnostic>,
}

impl NormalizedRecord {
    #[must_use]
    pub fn get(&self, field: TargetField) -> Option<&str> {
        self.fields.get(&field).map(|f| f.value.as_str())
    }

    #[must_use]
    pub fn cell_ref(&self, field: TargetField) -> Option<&SourceCellRef> {
        self.fields.get(&field).and_then(|f| f.source_cell.as_ref())
    }
}

/// Normalizes data rows according to `spec`, preserving source provenance and never silently coercing errors.
#[must_use]
pub fn normalize_rows(
    sheet_name: &str,
    rows: &[(SourceRowId, ParsedRow)],
    spec: &MappingSpec,
) -> Vec<NormalizedRecord> {
    let mut out = Vec::new();

    for (row_id, row) in rows {
        if row.status != RowStatus::Data {
            continue;
        }

        let mut fields = BTreeMap::new();
        let mut diagnostics = Vec::new();

        for fm in &spec.field_mappings {
            let (raw_val, extra_vals, cell_ref) =
                match extract_source_value(sheet_name, row, &fm.source) {
                    Ok(res) => res,
                    Err((cell_ref, e)) => {
                        diagnostics.push(NormalizationDiagnostic {
                            row_number: row.row_number,
                            cell_ref,
                            target_field: fm.target,
                            code: e.code().to_owned(),
                            message: e.message().to_owned(),
                        });
                        continue;
                    }
                };

            if let Some(SourceCellRef { .. }) = &cell_ref {
                if let FieldSource::Column { col_index, .. } = &fm.source {
                    if let Some(CellValue::FormulaNoCache { .. }) = row.cells.get(*col_index) {
                        diagnostics.push(NormalizationDiagnostic {
                            row_number: row.row_number,
                            cell_ref: cell_ref.clone(),
                            target_field: fm.target,
                            code: "NORM_FORMULA_NO_CACHE".to_owned(),
                            message: "Mapped cell contains a formula with no cached value"
                                .to_owned(),
                        });
                    }
                }
            }

            let transformed = match apply_transforms(raw_val, &extra_vals, &fm.transforms) {
                Ok(v) => v,
                Err(e) => {
                    diagnostics.push(NormalizationDiagnostic {
                        row_number: row.row_number,
                        cell_ref: cell_ref.clone(),
                        target_field: fm.target,
                        code: e.code().to_owned(),
                        message: e.message().to_owned(),
                    });
                    None
                }
            };

            let mut final_val = transformed.filter(|s| !s.trim().is_empty());
            if final_val.is_none() {
                if let Some(def) = &fm.default_value {
                    final_val = Some(def.clone());
                }
            }

            match final_val {
                None if fm.required => {
                    diagnostics.push(NormalizationDiagnostic {
                        row_number: row.row_number,
                        cell_ref,
                        target_field: fm.target,
                        code: "NORM_REQUIRED_MISSING".to_owned(),
                        message: format!("Required field {:?} is empty", fm.target),
                    });
                }
                Some(val) => {
                    // Validate implicit date / decimal fields against configured locale without silent coercion
                    let checked = validate_target_format(fm.target, &val, spec);
                    match checked {
                        Ok(normalized_str) => {
                            fields.insert(
                                fm.target,
                                NormalizedField {
                                    target: fm.target,
                                    value: normalized_str,
                                    source_cell: cell_ref,
                                },
                            );
                        }
                        Err((code, msg)) => {
                            diagnostics.push(NormalizationDiagnostic {
                                row_number: row.row_number,
                                cell_ref,
                                target_field: fm.target,
                                code,
                                message: msg,
                            });
                        }
                    }
                }
                None => {}
            }
        }

        // Apply voucher type rules or default voucher type if not mapped directly
        if !fields.contains_key(&TargetField::VoucherType) {
            let mut matched_type = None;
            for rule in &spec.voucher_type_rules {
                if let Some(f) = fields.get(&rule.match_field) {
                    if f.value
                        .trim()
                        .eq_ignore_ascii_case(&rule.equals_ignore_case)
                    {
                        matched_type = Some(rule.voucher_type.clone());
                        break;
                    }
                }
            }
            if let Some(vtype) = matched_type.or_else(|| spec.default_voucher_type.clone()) {
                fields.insert(
                    TargetField::VoucherType,
                    NormalizedField {
                        target: TargetField::VoucherType,
                        value: vtype,
                        source_cell: None,
                    },
                );
            }
        }

        fields
            .entry(TargetField::Currency)
            .or_insert_with(|| NormalizedField {
                target: TargetField::Currency,
                value: spec.default_currency.clone(),
                source_cell: None,
            });

        out.push(NormalizedRecord {
            source_row_id: *row_id,
            row_number: row.row_number,
            sheet_name: sheet_name.to_owned(),
            fields,
            diagnostics,
        });
    }

    out
}

type ExtractedSource = (Option<String>, Vec<Option<String>>, Option<SourceCellRef>);

fn extract_source_value(
    sheet_name: &str,
    row: &ParsedRow,
    source: &FieldSource,
) -> std::result::Result<ExtractedSource, (Option<SourceCellRef>, common::AppError)> {
    match source {
        FieldSource::Column { col_index, .. } => {
            let cell_ref = Some(SourceCellRef::new(
                sheet_name,
                row.row_number,
                *col_index + 1,
            ));
            let val = row
                .cells
                .get(*col_index)
                .and_then(CellValue::as_display_string);
            Ok((val, Vec::new(), cell_ref))
        }
        FieldSource::Constant(c) => Ok((Some(c.clone()), Vec::new(), None)),
        FieldSource::Calculated { inputs, steps } => {
            let mut vals: Vec<Option<String>> = Vec::with_capacity(inputs.len());
            let mut first_ref = None;
            for inp in inputs {
                let (v, _, r) = extract_source_value(sheet_name, row, inp)?;
                if first_ref.is_none() {
                    first_ref = r;
                }
                vals.push(v);
            }
            let first = vals.first().cloned().flatten();
            let rest = if vals.len() > 1 {
                vals[1..].to_vec()
            } else {
                Vec::new()
            };
            let computed =
                apply_transforms(first, &rest, steps).map_err(|e| (first_ref.clone(), e))?;
            Ok((computed, Vec::new(), first_ref))
        }
    }
}

fn validate_target_format(
    target: TargetField,
    raw: &str,
    spec: &MappingSpec,
) -> std::result::Result<String, (String, String)> {
    match target {
        TargetField::VoucherDate
        | TargetField::OriginalInvoiceDate
        | TargetField::MfgDate
        | TargetField::ExpiryDate => parse_date_value(raw, spec.date_locale)
            .map(|d| d.format("%Y-%m-%d").to_string())
            .map_err(|e| (e.code().to_owned(), e.message().to_owned())),
        TargetField::PartyGstin => Ok(raw.trim().to_ascii_uppercase()),
        TargetField::ReverseCharge => match raw.trim().to_ascii_lowercase().as_str() {
            "yes" | "y" | "true" | "1" => Ok("true".to_owned()),
            "no" | "n" | "false" | "0" => Ok("false".to_owned()),
            _ => Err((
                "NORM_BAD_BOOL".to_owned(),
                format!(
                    "Invalid boolean for ReverseCharge: '{raw}' (expected Yes/No or true/false)"
                ),
            )),
        },
        TargetField::DebitAmount
        | TargetField::CreditAmount
        | TargetField::Amount
        | TargetField::TaxableAmount
        | TargetField::CgstAmount
        | TargetField::SgstAmount
        | TargetField::IgstAmount
        | TargetField::CessAmount
        | TargetField::Quantity
        | TargetField::Rate
        | TargetField::DiscountPercent
        | TargetField::RunningBalance => parse_decimal_value(raw, spec.number_locale)
            .map(|d| d.to_string())
            .map_err(|e| (e.code().to_owned(), e.message().to_owned())),
        _ => Ok(raw.trim().to_owned()),
    }
}
