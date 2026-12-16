//! Manual file export adapter (XML, capability-gated JSON, formula-safe CSV,
//! GSTR-1/2B prep reports, and SHA-256 verified CA Audit Packs).

pub mod audit_pack;
pub mod gst_reports;

pub use audit_pack::{
    export_ca_audit_pack, AuditPackEntry, AuditPackExportResult, AuditPackManifest,
};
pub use gst_reports::{
    build_gstr1_report, reconcile_gstr2b_csv, Gstr1B2bRow, Gstr1B2cSummaryRow, Gstr1CdnrRow,
    Gstr1Report, Gstr2bDiffItem, Gstr2bMatchStatus, Gstr2bPurchaseRow, Gstr2bReconciliationReport,
    HsnSummaryRow,
};

use accounting::{CanonicalVoucher, EntryDirection};
use common::{AppError, Result, VoucherId};
use master_data::MasterEntity;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};
use tally_adapter::{TallyAdapter, TallyReleaseProfile};
use tally_json::TallyJsonAdapter;
use tally_xml::TallyXmlAdapter;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportFormat {
    TallyXml,
    TallyJson,
    AuditCsv,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportScope {
    FullBatch,
    SelectedVouchers(Vec<VoucherId>),
    MastersOnly,
    VouchersOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportResult {
    pub file_path: String,
    pub sha256: String,
    pub byte_size: u64,
    pub record_count: usize,
    pub format: ExportFormat,
    pub preview_excerpt: String,
}

/// Neutralizes CSV formula injection (Excel/Calc) by prefixing `'`.
#[must_use]
pub fn sanitize_csv_cell(raw: &str) -> String {
    let trimmed_start = raw.trim_start_matches(' ');
    if matches!(
        trimmed_start.chars().next(),
        Some('=' | '+' | '-' | '@' | '\t' | '\r')
    ) || matches!(raw.chars().next(), Some('\t' | '\r'))
    {
        format!("'{raw}")
    } else {
        raw.to_owned()
    }
}

pub fn validate_export_path(path: impl AsRef<Path>) -> Result<PathBuf> {
    let p = path.as_ref();
    if p.to_string_lossy().contains('\0') {
        return Err(AppError::security(
            "ERR_EXPORT_PATH_NULL",
            "Export path contains null bytes",
        ));
    }
    if p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(AppError::security(
            "ERR_EXPORT_PATH_TRAVERSAL",
            "Export path cannot contain '..' traversal segments",
        ));
    }
    if let Some(parent) = p.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| {
                AppError::persistence(
                    "ERR_EXPORT_DIR",
                    format!("Cannot create export directory: {e}"),
                )
            })?;
        }
    }
    Ok(p.to_path_buf())
}

#[allow(clippy::too_many_arguments)]
pub fn export_to_file(
    dest_path: impl AsRef<Path>,
    company_name: &str,
    masters: &[MasterEntity],
    vouchers: &[CanonicalVoucher],
    format: ExportFormat,
    scope: &ExportScope,
    profile: TallyReleaseProfile,
) -> Result<ExportResult> {
    let validated_path = validate_export_path(dest_path)?;

    let filtered_vouchers: Vec<CanonicalVoucher> = match scope {
        ExportScope::SelectedVouchers(ids) => vouchers
            .iter()
            .filter(|v| ids.contains(&v.id))
            .cloned()
            .collect(),
        ExportScope::MastersOnly => Vec::new(),
        ExportScope::FullBatch | ExportScope::VouchersOnly => vouchers.to_vec(),
    };

    let (bytes, record_count): (Vec<u8>, usize) = match format {
        ExportFormat::TallyXml => {
            let adapter = TallyXmlAdapter::new();
            let (body, count) = match scope {
                ExportScope::MastersOnly => (
                    adapter
                        .prepare_masters_payload(company_name, masters, profile)?
                        .body,
                    masters.len(),
                ),
                ExportScope::VouchersOnly | ExportScope::SelectedVouchers(_) => (
                    adapter
                        .prepare_vouchers_payload(company_name, &filtered_vouchers, profile)?
                        .body,
                    filtered_vouchers.len(),
                ),
                ExportScope::FullBatch => {
                    if masters.is_empty() {
                        (
                            adapter
                                .prepare_vouchers_payload(
                                    company_name,
                                    &filtered_vouchers,
                                    profile,
                                )?
                                .body,
                            filtered_vouchers.len(),
                        )
                    } else {
                        let m_xml = adapter
                            .prepare_masters_payload(company_name, masters, profile)?
                            .body;
                        let v_xml = adapter
                            .prepare_vouchers_payload(company_name, &filtered_vouchers, profile)?
                            .body;
                        // Combine into separate clearly delimited sections or bundle? For manual Tally import,
                        // keep separate valid ENVELOPEs if combined, or prefer separate files. Here we concatenate
                        // masters followed by vouchers only when masters are explicitly included.
                        (
                            format!("<!-- MASTERS -->\n{m_xml}\n<!-- VOUCHERS -->\n{v_xml}"),
                            masters.len() + filtered_vouchers.len(),
                        )
                    }
                }
            };
            (body.into_bytes(), count)
        }
        ExportFormat::TallyJson => {
            let adapter = TallyJsonAdapter::new();
            let payload = match scope {
                ExportScope::MastersOnly => {
                    adapter.prepare_masters_payload(company_name, masters, profile)?
                }
                _ => adapter.prepare_vouchers_payload(company_name, &filtered_vouchers, profile)?,
            };
            let count = payload.record_count;
            (payload.body.into_bytes(), count)
        }
        ExportFormat::AuditCsv => {
            let mut wtr = csv::Writer::from_writer(Vec::new());
            wtr.write_record([
                "VoucherId",
                "VoucherType",
                "Date",
                "VoucherNumber",
                "PartyLedger",
                "LedgerName",
                "Direction",
                "Amount",
                "Currency",
                "Narration",
                "SourceRows",
            ])
            .map_err(|e| AppError::internal("ERR_CSV_WRITE", e.to_string()))?;

            let mut count = 0usize;
            for v in &filtered_vouchers {
                let row_nums = v
                    .provenance
                    .row_numbers
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(";");
                for e in &v.entries {
                    let dir = match e.direction {
                        EntryDirection::Debit => "Debit",
                        EntryDirection::Credit => "Credit",
                    };
                    wtr.write_record([
                        &sanitize_csv_cell(&v.id.to_string()),
                        &sanitize_csv_cell(v.voucher_type.as_str()),
                        &sanitize_csv_cell(&v.voucher_date.format("%Y-%m-%d").to_string()),
                        &sanitize_csv_cell(&v.voucher_number),
                        &sanitize_csv_cell(
                            v.party_ledger
                                .as_ref()
                                .map(|p| p.ledger_name.as_str())
                                .unwrap_or(""),
                        ),
                        &sanitize_csv_cell(&e.ledger.ledger_name),
                        dir,
                        &e.amount.to_canonical_string(),
                        v.currency.as_str(),
                        &sanitize_csv_cell(&v.narration),
                        &sanitize_csv_cell(&row_nums),
                    ])
                    .map_err(|err| AppError::internal("ERR_CSV_WRITE", err.to_string()))?;
                    count += 1;
                }
            }
            let buf = wtr
                .into_inner()
                .map_err(|e| AppError::internal("ERR_CSV_FLUSH", e.to_string()))?;
            (buf, count)
        }
    };

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let sha256 = hex::encode(hasher.finalize());
    let byte_size = bytes.len() as u64;

    let preview_str = String::from_utf8_lossy(&bytes);
    let preview_excerpt: String = preview_str.chars().take(1200).collect();

    std::fs::write(&validated_path, &bytes).map_err(|e| {
        AppError::persistence(
            "ERR_EXPORT_WRITE",
            format!("Failed writing export file: {e}"),
        )
    })?;

    Ok(ExportResult {
        file_path: validated_path.to_string_lossy().into_owned(),
        sha256,
        byte_size,
        record_count,
        format,
        preview_excerpt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutralizes_csv_formula_injection_vectors() {
        assert_eq!(sanitize_csv_cell("=CMD|'/C calc'!A0"), "'=CMD|'/C calc'!A0");
        assert_eq!(sanitize_csv_cell("+1+1"), "'+1+1");
        assert_eq!(sanitize_csv_cell("-2+3"), "'-2+3");
        assert_eq!(sanitize_csv_cell("@SUM(A1:A2)"), "'@SUM(A1:A2)");
        assert_eq!(sanitize_csv_cell("\t=1"), "'\t=1");
        assert_eq!(sanitize_csv_cell("Normal Ledger"), "Normal Ledger");
    }
}
