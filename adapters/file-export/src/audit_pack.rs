//! CA Audit Pack bundler packaging Tally XML, formula-safe Audit CSV, GSTR-1 JSON & HSN CSV,
//! reconciliation history, audit trail, and a SHA-256 `manifest.json` inside a `.zip` archive.

use crate::gst_reports::build_gstr1_report;
use crate::{export_to_file, validate_export_path, ExportFormat, ExportScope};
use accounting::CanonicalVoucher;
use chrono::Utc;
use common::{AppError, Result};
use master_data::MasterEntity;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::Path;
use tally_adapter::{TallyAdapter, TallyReleaseProfile};
use tally_xml::TallyXmlAdapter;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditPackEntry {
    pub name: String,
    pub sha256: String,
    pub byte_size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditPackManifest {
    pub format_version: String,
    pub created_at: String,
    pub company_name: String,
    pub batch_id: String,
    pub batch_name: String,
    pub voucher_count: usize,
    pub entries: Vec<AuditPackEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditPackExportResult {
    pub zip_path: String,
    pub zip_sha256: String,
    pub zip_byte_size: u64,
    pub manifest: AuditPackManifest,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Packages a deterministic CA Audit Pack `.zip` archive at `dest_zip_path` with per-file SHA-256 checksums.
#[allow(clippy::too_many_arguments)]
pub fn export_ca_audit_pack(
    dest_zip_path: impl AsRef<Path>,
    company_name: &str,
    batch_id: &str,
    batch_name: &str,
    masters: &[MasterEntity],
    vouchers: &[CanonicalVoucher],
    reconciliations_json: &str,
    audit_events_json: &str,
    profile: TallyReleaseProfile,
) -> Result<AuditPackExportResult> {
    let validated_path = validate_export_path(dest_zip_path)?;

    // Build XML payload in-memory using TallyXmlAdapter
    let xml_adapter = TallyXmlAdapter::new();
    let vouchers_xml = if masters.is_empty() {
        xml_adapter
            .prepare_vouchers_payload(company_name, vouchers, profile)?
            .body
    } else {
        let m_xml = xml_adapter
            .prepare_masters_payload(company_name, masters, profile)?
            .body;
        let v_xml = xml_adapter
            .prepare_vouchers_payload(company_name, vouchers, profile)?
            .body;
        format!("<!-- MASTERS -->\n{m_xml}\n<!-- VOUCHERS -->\n{v_xml}")
    };

    // Build formula-safe Audit CSV via a scratch sibling path removed immediately after reading bytes
    let scratch_csv = validated_path.with_extension("audit-pack-tmp.csv");
    export_to_file(
        &scratch_csv,
        company_name,
        masters,
        vouchers,
        ExportFormat::AuditCsv,
        &ExportScope::VouchersOnly,
        profile,
    )?;
    let audit_csv_bytes = std::fs::read(&scratch_csv).map_err(|e| {
        AppError::persistence("ERR_AUDIT_PACK_CSV", format!("Failed reading CSV: {e}"))
    })?;
    let _ = std::fs::remove_file(&scratch_csv);

    let gstr1 = build_gstr1_report(vouchers);
    let gstr1_json = serde_json::to_vec_pretty(&gstr1)
        .map_err(|e| AppError::internal("ERR_GSTR1_JSON", e.to_string()))?;
    let gstr1_hsn_csv = gstr1.to_hsn_csv()?.into_bytes();

    let payload_files: Vec<(&str, Vec<u8>)> = vec![
        ("vouchers_tally.xml", vouchers_xml.into_bytes()),
        ("audit_register.csv", audit_csv_bytes),
        ("gstr1_summary.json", gstr1_json),
        ("gstr1_hsn.csv", gstr1_hsn_csv),
        (
            "reconciliation_history.json",
            reconciliations_json.as_bytes().to_vec(),
        ),
        ("audit_trail.json", audit_events_json.as_bytes().to_vec()),
    ];

    let entries: Vec<AuditPackEntry> = payload_files
        .iter()
        .map(|(name, bytes)| AuditPackEntry {
            name: (*name).to_owned(),
            sha256: sha256_hex(bytes),
            byte_size: bytes.len() as u64,
        })
        .collect();

    let manifest = AuditPackManifest {
        format_version: "opentally-audit-pack-v1".to_owned(),
        created_at: Utc::now().to_rfc3339(),
        company_name: company_name.to_owned(),
        batch_id: batch_id.to_owned(),
        batch_name: batch_name.to_owned(),
        voucher_count: vouchers.len(),
        entries,
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| AppError::internal("ERR_AUDIT_MANIFEST", e.to_string()))?;

    let mut zip_buf: Vec<u8> = Vec::new();
    {
        let mut writer = ZipWriter::new(std::io::Cursor::new(&mut zip_buf));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        for (name, bytes) in &payload_files {
            writer
                .start_file(*name, options)
                .map_err(|e| AppError::internal("ERR_ZIP_START", e.to_string()))?;
            writer
                .write_all(bytes)
                .map_err(|e| AppError::internal("ERR_ZIP_WRITE", e.to_string()))?;
        }
        writer
            .start_file("manifest.json", options)
            .map_err(|e| AppError::internal("ERR_ZIP_START_MANIFEST", e.to_string()))?;
        writer
            .write_all(&manifest_bytes)
            .map_err(|e| AppError::internal("ERR_ZIP_WRITE_MANIFEST", e.to_string()))?;
        writer
            .finish()
            .map_err(|e| AppError::internal("ERR_ZIP_FINISH", e.to_string()))?;
    }

    let zip_sha256 = sha256_hex(&zip_buf);
    let zip_byte_size = zip_buf.len() as u64;
    std::fs::write(&validated_path, &zip_buf).map_err(|e| {
        AppError::persistence("ERR_AUDIT_PACK_WRITE", format!("Failed writing zip: {e}"))
    })?;

    Ok(AuditPackExportResult {
        zip_path: validated_path.to_string_lossy().into_owned(),
        zip_sha256,
        zip_byte_size,
        manifest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use accounting::{
        EntryDirection, LedgerReference, PostingState, ValidationState, VoucherEntry,
        VoucherProvenance, VoucherType,
    };
    use chrono::NaiveDate;
    use common::{CompanyId, CurrencyCode, ImportJobId, Money, VoucherEntryId, VoucherId};
    use std::io::Read;
    use tempfile::TempDir;

    #[test]
    fn creates_verifiable_ca_audit_pack_zip_with_sha256_manifest() {
        let dir = TempDir::new().unwrap();
        let zip_path = dir.path().join("ca_audit_pack.zip");
        let cur = CurrencyCode::inr();
        let amt = Money::parse_decimal_str("1180.00", cur.clone()).unwrap();
        let v = CanonicalVoucher {
            id: VoucherId::new(),
            company_id: CompanyId::new(),
            voucher_type: VoucherType::Sales,
            voucher_number: "INV-01".to_owned(),
            reference: String::new(),
            voucher_date: NaiveDate::from_ymd_opt(2026, 4, 15).unwrap(),
            party_ledger: Some(LedgerReference::unresolved("Acme Corp")),
            narration: "Audit pack sale".to_owned(),
            currency: cur,
            entries: vec![
                VoucherEntry {
                    id: VoucherEntryId::new(),
                    ledger: LedgerReference::unresolved("Acme Corp"),
                    direction: EntryDirection::Debit,
                    amount: amt.clone(),
                    is_party_line: true,
                    bill_allocations: vec![],
                    cost_centre_allocations: vec![],
                    source_row_ids: vec![],
                },
                VoucherEntry {
                    id: VoucherEntryId::new(),
                    ledger: LedgerReference::unresolved("Sales"),
                    direction: EntryDirection::Credit,
                    amount: amt,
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
            grouping_key: "INV-01".to_owned(),
            grouping_explanation: "Exact".to_owned(),
            validation_state: ValidationState::Valid,
            posting_state: PostingState::Unposted,
        };

        let res = export_ca_audit_pack(
            &zip_path,
            "Acme Ltd",
            "batch-1",
            "April Batch",
            &[],
            &[v],
            "[]",
            "[]",
            TallyReleaseProfile::TallyPrime1To6,
        )
        .unwrap();

        assert_eq!(res.manifest.entries.len(), 6);
        assert!(res.zip_byte_size > 0);

        let file = std::fs::File::open(&zip_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        assert_eq!(archive.len(), 7);
        for entry in &res.manifest.entries {
            let mut f = archive.by_name(&entry.name).unwrap();
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).unwrap();
            assert_eq!(sha256_hex(&buf), entry.sha256);
        }
    }
}
