use crate::AppState;
use accounting::{
    apply_voucher_round_off, CanonicalVoucher, EntryDirection, LedgerReference, MasterMatchStatus,
    PostingState, RoundOffConfig, ValidationState, VoucherEntry, VoucherType,
};
use batch::BatchState;
use chrono::{NaiveDate, Utc};
use common::{
    AppError, BatchId, CompanyId, ConnectionId, ImportJobId, MappingVersionId, MasterId, Money,
    PostingChunkId, SourceFileId, SourceRowId, ValidationIssueId, VoucherEntryId, VoucherId,
    WorksheetId, WorkspaceId,
};
use file_export::{
    build_gstr1_report, export_ca_audit_pack, reconcile_gstr2b_csv, AuditPackExportResult,
    ExportFormat, ExportScope, Gstr1Report, Gstr2bReconciliationReport,
};
use grouping::{merge_voucher_groups, split_voucher_group, GroupingStrategy};
use ingestion::{parse_decimal_value, DateLocale, NumberLocale};
use mapping::{
    evaluate_narration_rules, match_presets_against_headers, parse_portable_template,
    serialize_portable_template, verify_bank_running_balances, FieldMapping, FieldSource,
    MappingSpec, NarrationRule, PortableTemplatePackage, PresetMatch, RunningBalanceDiscrepancy,
    TargetField,
};
use master_data::{
    import_masters_from_csv, match_master_name, MasterEntity, MasterKind, MasterSource,
    MatchOutcome,
};
use opentally_core::CancellationToken;
use persistence::{
    BackupService, BatchPostingRepository, CompanySummaryRecord, EncryptedBackupManifest,
    ImportRepository, TallyConnectionRecord, WorkspaceRepository,
};
use reconciliation::{
    analyze_cross_batch_duplicates, build_manual_reconciliation, compute_two_way_diff,
    create_reversal_vouchers, ChunkStatus, DuplicateForensicReport, HistoricalVoucherRef,
    ReconciliationOutcome, RemoteVoucherSnapshot, TwoWayDiffReport,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::str::FromStr;
use tally_adapter::{EndpointConfig, TallyAdapter, TallyReleaseProfile};
use tally_xml::{parse_daybook_vouchers_xml, translate_line_errors};
use tauri::{Emitter, State};
use validation::{
    validate_vouchers, HistoricalVoucherFingerprint, ResolutionStatus, Severity, ValidationContext,
    ValidationIssue, ValidationReport,
};

fn to_ipc_err(e: AppError) -> String {
    format!("[{}] {}", e.code(), e.message())
}

fn parse_uuid<T, E: std::fmt::Display>(
    raw: &str,
    f: impl FnOnce(&str) -> std::result::Result<T, E>,
) -> Result<T, String> {
    f(raw).map_err(|e| format!("[ERR_INVALID_ID] {e}"))
}

// ============================================================================
// IPC DTOs (Money always transported as canonical decimal strings)
// ============================================================================

#[derive(Serialize)]
pub struct WorkspaceDto {
    pub id: String,
    pub name: String,
    pub description: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Serialize)]
pub struct CompanyProfileDto {
    pub id: String,
    pub workspace_id: String,
    pub display_name: String,
    pub tally_company_name: String,
    pub default_currency: String,
    pub currency_scale: u32,
    pub fiscal_year_start: Option<String>,
    pub fiscal_year_end: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct TallyConnectionDto {
    pub id: Option<String>,
    pub workspace_id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub use_tls: bool,
    pub allow_lan: bool,
    pub lan_warning_acknowledged: bool,
    pub release_profile: String,
    pub connect_timeout_ms: u64,
    pub request_timeout_ms: u64,
}

#[derive(Serialize)]
pub struct WorksheetSummaryDto {
    pub id: String,
    pub sheet_name: String,
    pub sheet_index: usize,
    pub total_rows: usize,
    pub total_cols: usize,
    pub detected_header_row: Option<usize>,
    pub headerless: bool,
    pub preview_headers: Vec<String>,
    pub merged_regions: Vec<String>,
}

#[derive(Serialize)]
pub struct SourceFileInspectionDto {
    pub source_file_id: String,
    pub file_name: String,
    pub canonical_path: String,
    pub format: String,
    pub sha256: String,
    pub byte_size: u64,
    pub worksheets: Vec<WorksheetSummaryDto>,
}

#[derive(Serialize)]
pub struct CellDiagnosticDto {
    pub a1_ref: String,
    pub code: String,
    pub message: String,
}

#[derive(Serialize)]
pub struct SourceRowDto {
    pub id: String,
    pub row_number: usize,
    pub status: String,
    pub cells: Vec<String>,
    pub diagnostics: Vec<CellDiagnosticDto>,
}

#[derive(Serialize)]
pub struct IngestionResultDto {
    pub import_job_id: String,
    pub total_rows: usize,
    pub data_rows: usize,
    pub blank_rows: usize,
    pub malformed_rows: usize,
    pub formula_cells: usize,
    pub formula_no_cache_cells: usize,
    pub diagnostics: Vec<CellDiagnosticDto>,
}

#[derive(Deserialize)]
pub struct FieldMappingInputDto {
    pub target: String,
    pub col_index: usize,
    pub col_name: String,
    pub constant_value: Option<String>,
    pub default_value: Option<String>,
    pub required: bool,
}

#[derive(Serialize)]
pub struct MappingTemplateDto {
    pub template_id: String,
    pub version_id: String,
    pub name: String,
    pub version_number: u32,
    pub spec_json: String,
}

#[derive(Serialize)]
pub struct BillAllocationDto {
    pub bill_type: String,
    pub bill_name: String,
    pub amount: String,
    pub credit_period: Option<String>,
}

#[derive(Serialize)]
pub struct CostCentreAllocationDto {
    pub category_name: String,
    pub cost_centre_name: String,
    pub amount: String,
}

#[derive(Serialize)]
pub struct InventoryLineDto {
    pub stock_item_name: String,
    pub godown_name: Option<String>,
    pub unit_name: String,
    pub quantity: String,
    pub rate: String,
    pub amount: String,
    pub discount_percent: Option<String>,
    pub batch_name: Option<String>,
    pub mfg_date: Option<String>,
    pub expiry_date: Option<String>,
    pub ledger_name: Option<String>,
}

#[derive(Serialize)]
pub struct VoucherEntryDto {
    pub id: String,
    pub ledger_name: String,
    pub direction: String,
    pub amount: String,
    pub currency: String,
    pub is_party_line: bool,
    pub match_status: String,
    pub bill_allocations: Vec<BillAllocationDto>,
    pub cost_centre_allocations: Vec<CostCentreAllocationDto>,
}

#[derive(Serialize)]
pub struct TaxDetailDto {
    pub tax_regime: String,
    pub supply_type: String,
    pub taxable_amount: String,
    pub cgst_amount: String,
    pub sgst_amount: String,
    pub igst_amount: String,
    pub cess_amount: String,
    pub hsn_sac: Option<String>,
    pub party_gstin: Option<String>,
    pub place_of_supply: Option<String>,
    pub reverse_charge: bool,
    pub original_invoice_number: Option<String>,
    pub original_invoice_date: Option<String>,
}

#[derive(Serialize)]
pub struct VoucherDto {
    pub id: String,
    pub voucher_type: String,
    pub voucher_number: String,
    pub reference: String,
    pub voucher_date: String,
    pub party_ledger: Option<String>,
    pub narration: String,
    pub currency: String,
    pub total_debit: String,
    pub total_credit: String,
    pub balanced: bool,
    pub grouping_key: String,
    pub grouping_explanation: String,
    pub validation_state: String,
    pub posting_state: String,
    pub row_numbers: Vec<usize>,
    pub cell_refs: Vec<String>,
    pub entries: Vec<VoucherEntryDto>,
    pub tax_details: Vec<TaxDetailDto>,
    pub inventory_lines: Vec<InventoryLineDto>,
}

#[derive(Serialize)]
pub struct ImportedPortableTemplateDto {
    pub template: MappingTemplateDto,
    pub category: String,
    pub narration_rules: Vec<NarrationRule>,
}

#[derive(Deserialize)]
pub struct VoucherEntryEditDto {
    pub id: Option<String>,
    pub ledger_name: String,
    pub direction: String,
    pub amount: String,
    pub is_party_line: bool,
}

#[derive(Deserialize)]
pub struct VoucherInlineEditInputDto {
    pub voucher_id: String,
    pub voucher_type: String,
    pub voucher_date: String,
    pub voucher_number: String,
    pub reference: String,
    pub party_ledger: Option<String>,
    pub narration: String,
    pub entries: Vec<VoucherEntryEditDto>,
}

#[derive(Deserialize)]
#[serde(tag = "kind")]
pub enum BulkEditOperationDto {
    ReplaceLedger {
        from: String,
        to: String,
    },
    SetVoucherType {
        voucher_type: String,
    },
    FindReplaceNarration {
        find: String,
        replace: String,
    },
    ApplyRoundOff {
        ledger_name: String,
        max_tolerance: String,
    },
}

#[derive(Serialize)]
pub struct VoucherMutationResultDto {
    pub vouchers: Vec<VoucherDto>,
    pub issues: Vec<ValidationIssueDto>,
    pub modified_count: usize,
    pub can_undo: bool,
    pub can_redo: bool,
}

#[derive(Serialize)]
pub struct TranslatedTallyErrorDto {
    pub raw: String,
    pub category: String,
    pub summary: String,
    pub suggested_fix: String,
}

#[derive(Serialize)]
pub struct ValidationIssueDto {
    pub id: String,
    pub voucher_id: Option<String>,
    pub source_row_id: Option<String>,
    pub cell_ref: Option<String>,
    pub field_path: String,
    pub code: String,
    pub severity: String,
    pub message: String,
    pub rule_id: String,
    pub rule_version: String,
    pub suggested_action: Option<String>,
    pub resolution_status: String,
}

#[derive(Serialize)]
pub struct PipelineResultDto {
    pub vouchers: Vec<VoucherDto>,
    pub issues: Vec<ValidationIssueDto>,
    pub error_count: usize,
    pub warning_count: usize,
}

#[derive(Serialize)]
pub struct MasterDto {
    pub id: String,
    pub company_id: String,
    pub kind: String,
    pub name: String,
    pub parent_name: Option<String>,
    pub source: String,
}

#[derive(Serialize)]
pub struct MasterCandidateDto {
    pub master_id: String,
    pub master_name: String,
    pub parent_name: Option<String>,
    pub score_bps: u16,
}

#[derive(Serialize)]
pub struct MasterMatchSuggestionDto {
    pub source_ledger_name: String,
    pub outcome: String,
    pub candidates: Vec<MasterCandidateDto>,
}

#[derive(Serialize)]
pub struct BatchDto {
    pub id: String,
    pub workspace_id: String,
    pub company_id: String,
    pub import_job_id: Option<String>,
    pub name: String,
    pub state: String,
    pub total_vouchers: usize,
    pub total_debit: String,
    pub total_credit: String,
    pub currency: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Serialize)]
pub struct PostingChunkDto {
    pub id: String,
    pub chunk_index: usize,
    pub chunk_kind: String,
    pub payload_sha256: String,
    pub status: String,
    pub attempt_count: usize,
    pub can_safe_retry: bool,
    pub updated_at: String,
}

#[derive(Serialize)]
pub struct PostingStartDto {
    pub plan_id: String,
    pub batch_state: String,
    pub chunks: Vec<PostingChunkDto>,
}

#[derive(Serialize)]
pub struct ReconciliationDto {
    pub id: String,
    pub batch_id: String,
    pub chunk_id: Option<String>,
    pub outcome: String,
    pub expected_count: usize,
    pub confirmed_count: usize,
    pub rejected_count: usize,
    pub ignored_or_altered_count: usize,
    pub details_json: String,
    pub verified_by: String,
    pub verified_at: String,
}

#[derive(Serialize)]
pub struct ExportResultDto {
    pub file_path: String,
    pub sha256: String,
    pub byte_size: u64,
    pub record_count: usize,
    pub format: String,
    pub preview_excerpt: String,
}

#[derive(Serialize)]
pub struct ConnectionTestDto {
    pub reachable: bool,
    pub active_company: Option<String>,
    pub companies: Vec<String>,
    pub supports_native_json: bool,
    pub notes: String,
}

#[derive(Serialize)]
pub struct AuditEventDto {
    pub id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub action: String,
    pub actor: String,
    pub summary: String,
    pub created_at: String,
}

#[derive(Serialize)]
pub struct BackupManifestDto {
    pub backup_path: String,
    pub manifest_path: String,
    pub sha256: String,
    pub byte_size: u64,
    pub created_at: String,
    pub schema_version: i64,
}

// ============================================================================
// Helpers
// ============================================================================

fn voucher_to_dto(v: &CanonicalVoucher) -> VoucherDto {
    let dr = v
        .total_debits()
        .unwrap_or_else(|_| Money::zero(v.currency.clone()));
    let cr = v
        .total_credits()
        .unwrap_or_else(|_| Money::zero(v.currency.clone()));
    VoucherDto {
        id: v.id.to_string(),
        voucher_type: v.voucher_type.as_str().to_owned(),
        voucher_number: v.voucher_number.clone(),
        reference: v.reference.clone(),
        voucher_date: v.voucher_date.format("%Y-%m-%d").to_string(),
        party_ledger: v.party_ledger.as_ref().map(|p| p.ledger_name.clone()),
        narration: v.narration.clone(),
        currency: v.currency.as_str().to_owned(),
        total_debit: dr.to_canonical_string(),
        total_credit: cr.to_canonical_string(),
        balanced: v.is_balanced().unwrap_or(false),
        grouping_key: v.grouping_key.clone(),
        grouping_explanation: v.grouping_explanation.clone(),
        validation_state: format!("{:?}", v.validation_state),
        posting_state: format!("{:?}", v.posting_state),
        row_numbers: v.provenance.row_numbers.clone(),
        cell_refs: v.provenance.cell_refs.clone(),
        entries: v
            .entries
            .iter()
            .map(|e| VoucherEntryDto {
                id: e.id.to_string(),
                ledger_name: e.ledger.ledger_name.clone(),
                direction: format!("{:?}", e.direction),
                amount: e.amount.to_canonical_string(),
                currency: e.amount.currency().as_str().to_owned(),
                is_party_line: e.is_party_line,
                match_status: format!("{:?}", e.ledger.match_status),
                bill_allocations: e
                    .bill_allocations
                    .iter()
                    .map(|b| BillAllocationDto {
                        bill_type: b.bill_type.as_tally_str().to_owned(),
                        bill_name: b.bill_name.clone(),
                        amount: b.amount.to_canonical_string(),
                        credit_period: b.credit_period.clone(),
                    })
                    .collect(),
                cost_centre_allocations: e
                    .cost_centre_allocations
                    .iter()
                    .map(|c| CostCentreAllocationDto {
                        category_name: c.category_name.clone(),
                        cost_centre_name: c.cost_centre_name.clone(),
                        amount: c.amount.to_canonical_string(),
                    })
                    .collect(),
            })
            .collect(),
        inventory_lines: v
            .inventory_lines
            .iter()
            .map(|item| InventoryLineDto {
                stock_item_name: item.stock_item_name.clone(),
                godown_name: item.godown_name.clone(),
                unit_name: item.unit_name.clone(),
                quantity: item.quantity.to_string(),
                rate: item.rate.to_canonical_string(),
                amount: item.amount.to_canonical_string(),
                discount_percent: item.discount_percent.map(|d| d.to_string()),
                batch_name: item.batch_name.clone(),
                mfg_date: item.mfg_date.map(|d| d.format("%Y-%m-%d").to_string()),
                expiry_date: item.expiry_date.map(|d| d.format("%Y-%m-%d").to_string()),
                ledger_name: item.ledger_name.clone(),
            })
            .collect(),
        tax_details: v
            .tax_details
            .iter()
            .map(|t| TaxDetailDto {
                tax_regime: t.tax_regime.clone(),
                supply_type: t.supply_type.clone(),
                taxable_amount: t.taxable_amount.to_canonical_string(),
                cgst_amount: t.cgst_amount.to_canonical_string(),
                sgst_amount: t.sgst_amount.to_canonical_string(),
                igst_amount: t.igst_amount.to_canonical_string(),
                cess_amount: t.cess_amount.to_canonical_string(),
                hsn_sac: t.hsn_sac.clone(),
                party_gstin: t.party_gstin.clone(),
                place_of_supply: t.place_of_supply.clone(),
                reverse_charge: t.reverse_charge,
                original_invoice_number: t.original_invoice_number.clone(),
                original_invoice_date: t
                    .original_invoice_date
                    .map(|d| d.format("%Y-%m-%d").to_string()),
            })
            .collect(),
    }
}

struct CancelGuard<'a> {
    map: &'a std::sync::Mutex<std::collections::HashMap<String, CancellationToken>>,
    key: String,
}

impl<'a> CancelGuard<'a> {
    fn register(
        map: &'a std::sync::Mutex<std::collections::HashMap<String, CancellationToken>>,
        key: impl Into<String>,
    ) -> (Self, CancellationToken) {
        let key = key.into();
        let token = CancellationToken::new();
        if let Ok(mut guard) = map.lock() {
            guard.insert(key.clone(), token.clone());
        }
        (Self { map, key }, token)
    }
}

impl Drop for CancelGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.map.lock() {
            guard.remove(&self.key);
        }
    }
}

const MAX_UNDO_SNAPSHOTS: usize = 25;

fn push_undo_snapshot(state: &AppState, job_id: ImportJobId, snapshot: Vec<CanonicalVoucher>) {
    if let Ok(mut guard) = state.undo_history.lock() {
        let entry = guard.entry(job_id).or_default();
        if entry.0.len() >= MAX_UNDO_SNAPSHOTS {
            entry.0.remove(0);
        }
        entry.0.push(snapshot);
        entry.1.clear();
    }
}

fn undo_flags(state: &AppState, job_id: ImportJobId) -> (bool, bool) {
    if let Ok(guard) = state.undo_history.lock() {
        if let Some((undo, redo)) = guard.get(&job_id) {
            return (!undo.is_empty(), !redo.is_empty());
        }
    }
    (false, false)
}

fn parse_target_field(raw: &str) -> Result<TargetField, String> {
    serde_json::from_str::<TargetField>(&format!("\"{raw}\""))
        .map_err(|_| format!("[ERR_TARGET_FIELD] Unknown TargetField '{raw}'"))
}

fn build_val_ctx(state: &AppState, company_id: CompanyId) -> Result<ValidationContext, String> {
    let company = WorkspaceRepository::new(&state.engine.db)
        .get_company(company_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_COMPANY_NOT_FOUND] Company not found".to_owned())?;
    let masters = state.engine.load_masters(company_id).map_err(to_ipc_err)?;
    let fiscal_year_start = company
        .fiscal_year_start
        .as_deref()
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
    let fiscal_year_end = company
        .fiscal_year_end
        .as_deref()
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());

    let historical: Vec<HistoricalVoucherFingerprint> = Vec::new();
    Ok(ValidationContext {
        target_company_name: company.tally_company_name,
        fiscal_year_start,
        fiscal_year_end,
        masters,
        historical_vouchers: historical,
        target_supports_inventory: false,
    })
}

fn load_job_vouchers(
    state: &AppState,
    job_id: ImportJobId,
) -> Result<Vec<CanonicalVoucher>, String> {
    let recs = ImportRepository::new(&state.engine.db)
        .list_vouchers_for_job(job_id)
        .map_err(to_ipc_err)?;
    recs.into_iter()
        .map(|r| {
            serde_json::from_str::<CanonicalVoucher>(&r.payload_json)
                .map_err(|e| format!("[ERR_VCH_DESER] {e}"))
        })
        .collect()
}

fn persist_revalidated_vouchers(
    state: &AppState,
    job_id: ImportJobId,
    vouchers: &mut [CanonicalVoucher],
    ctx: &ValidationContext,
) -> Result<ValidationReport, String> {
    let report = validate_vouchers(vouchers, ctx);
    let now = Utc::now().to_rfc3339();
    let mut voucher_records = Vec::with_capacity(vouchers.len());
    let mut source_links = Vec::new();
    for v in vouchers.iter_mut() {
        let v_issues: Vec<_> = report
            .issues
            .iter()
            .filter(|i| i.voucher_id == Some(v.id))
            .collect();
        v.validation_state = if v_issues.iter().any(|i| i.severity == Severity::Error) {
            ValidationState::HasErrors
        } else if v_issues.iter().any(|i| i.severity == Severity::Warning) {
            ValidationState::HasWarningsOnly
        } else {
            ValidationState::Valid
        };
        for (idx, rid) in v.provenance.source_row_ids.iter().enumerate() {
            source_links.push((
                v.id,
                *rid,
                v.provenance.row_numbers.get(idx).copied().unwrap_or(0),
            ));
        }
        voucher_records.push(persistence::VoucherRecord {
            id: v.id,
            batch_id: None,
            import_job_id: job_id,
            company_id: v.company_id,
            voucher_type: v.voucher_type.as_str().to_owned(),
            voucher_number: v.voucher_number.clone(),
            reference: v.reference.clone(),
            voucher_date: v.voucher_date.format("%Y-%m-%d").to_string(),
            party_ledger_name: v.party_ledger.as_ref().map(|p| p.ledger_name.clone()),
            narration: v.narration.clone(),
            currency: v.currency.as_str().to_owned(),
            currency_scale: v.currency.scale(),
            grouping_key: v.grouping_key.clone(),
            grouping_explanation: v.grouping_explanation.clone(),
            validation_state: format!("{:?}", v.validation_state),
            posting_state: format!("{:?}", v.posting_state),
            payload_json: serde_json::to_string(v).map_err(|e| format!("[ERR_JSON] {e}"))?,
            created_at: now.clone(),
            updated_at: now.clone(),
        });
    }

    let imp_repo = ImportRepository::new(&state.engine.db);
    imp_repo
        .replace_job_vouchers(job_id, &voucher_records, &source_links)
        .map_err(to_ipc_err)?;

    let db_issues: Vec<persistence::ValidationIssueRecord> = report
        .issues
        .iter()
        .map(|i| persistence::ValidationIssueRecord {
            id: i.id,
            import_job_id: job_id,
            voucher_id: i.voucher_id,
            source_row_id: i.source_row_id,
            cell_ref: i.cell_ref.clone(),
            field_path: i.field_path.clone(),
            code: i.code.clone(),
            severity: format!("{:?}", i.severity),
            message: i.message.clone(),
            rule_id: i.rule_id.clone(),
            rule_version: i.rule_version.clone(),
            suggested_action: i.suggested_action.clone(),
            resolution_status: format!("{:?}", i.resolution_status),
            created_at: now.clone(),
        })
        .collect();
    imp_repo
        .replace_validation_issues(job_id, &db_issues)
        .map_err(to_ipc_err)?;

    Ok(report)
}

fn db_issues_to_dto(recs: Vec<persistence::ValidationIssueRecord>) -> Vec<ValidationIssueDto> {
    recs.into_iter()
        .map(|i| ValidationIssueDto {
            id: i.id.to_string(),
            voucher_id: i.voucher_id.map(|v| v.to_string()),
            source_row_id: i.source_row_id.map(|r| r.to_string()),
            cell_ref: i.cell_ref,
            field_path: i.field_path,
            code: i.code,
            severity: i.severity,
            message: i.message,
            rule_id: i.rule_id,
            rule_version: i.rule_version,
            suggested_action: i.suggested_action,
            resolution_status: i.resolution_status,
        })
        .collect()
}

fn db_issues_to_domain(recs: &[persistence::ValidationIssueRecord]) -> Vec<ValidationIssue> {
    recs.iter()
        .map(|r| ValidationIssue {
            id: r.id,
            code: r.code.clone(),
            severity: match r.severity.as_str() {
                "Error" => Severity::Error,
                "Warning" => Severity::Warning,
                _ => Severity::Info,
            },
            message: r.message.clone(),
            rule_id: r.rule_id.clone(),
            rule_version: r.rule_version.clone(),
            voucher_id: r.voucher_id,
            source_row_id: r.source_row_id,
            cell_ref: r.cell_ref.clone(),
            field_path: r.field_path.clone(),
            suggested_action: r.suggested_action.clone(),
            resolution_status: match r.resolution_status.as_str() {
                "Resolved" => ResolutionStatus::Resolved,
                "AcknowledgedWarning" => ResolutionStatus::AcknowledgedWarning,
                _ => ResolutionStatus::Open,
            },
        })
        .collect()
}

// ============================================================================
// Commands
// ============================================================================

#[tauri::command]
pub fn workspace_list(state: State<'_, AppState>) -> Result<Vec<WorkspaceDto>, String> {
    let rows = WorkspaceRepository::new(&state.engine.db)
        .list_workspaces()
        .map_err(to_ipc_err)?;
    Ok(rows
        .into_iter()
        .map(|w| WorkspaceDto {
            id: w.id.to_string(),
            name: w.name,
            description: w.description,
            created_at: w.created_at,
            updated_at: w.updated_at,
        })
        .collect())
}

#[tauri::command]
pub fn workspace_create(
    state: State<'_, AppState>,
    name: String,
    description: String,
) -> Result<WorkspaceDto, String> {
    let w = WorkspaceRepository::new(&state.engine.db)
        .create_workspace(&name, &description)
        .map_err(to_ipc_err)?;
    Ok(WorkspaceDto {
        id: w.id.to_string(),
        name: w.name,
        description: w.description,
        created_at: w.created_at,
        updated_at: w.updated_at,
    })
}

#[tauri::command]
pub fn workspace_list_companies(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<CompanyProfileDto>, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let rows = WorkspaceRepository::new(&state.engine.db)
        .list_companies(ws_id)
        .map_err(to_ipc_err)?;
    Ok(rows
        .into_iter()
        .map(|c| CompanyProfileDto {
            id: c.id.to_string(),
            workspace_id: c.workspace_id.to_string(),
            display_name: c.display_name,
            tally_company_name: c.tally_company_name,
            default_currency: c.default_currency,
            currency_scale: c.currency_scale,
            fiscal_year_start: c.fiscal_year_start,
            fiscal_year_end: c.fiscal_year_end,
        })
        .collect())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn workspace_create_company(
    state: State<'_, AppState>,
    workspace_id: String,
    display_name: String,
    tally_company_name: String,
    default_currency: String,
    currency_scale: u32,
    fiscal_year_start: Option<String>,
    fiscal_year_end: Option<String>,
) -> Result<CompanyProfileDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let c = WorkspaceRepository::new(&state.engine.db)
        .create_company_profile(
            ws_id,
            &display_name,
            &tally_company_name,
            &default_currency,
            currency_scale,
            fiscal_year_start.as_deref(),
            fiscal_year_end.as_deref(),
        )
        .map_err(to_ipc_err)?;
    Ok(CompanyProfileDto {
        id: c.id.to_string(),
        workspace_id: c.workspace_id.to_string(),
        display_name: c.display_name,
        tally_company_name: c.tally_company_name,
        default_currency: c.default_currency,
        currency_scale: c.currency_scale,
        fiscal_year_start: c.fiscal_year_start,
        fiscal_year_end: c.fiscal_year_end,
    })
}

#[tauri::command]
pub fn source_file_inspect(
    state: State<'_, AppState>,
    workspace_id: String,
    file_path: String,
) -> Result<SourceFileInspectionDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let (file_rec, sheets, insp) = state
        .engine
        .inspect_and_register_file(ws_id, &file_path)
        .map_err(to_ipc_err)?;
    let worksheets = sheets
        .into_iter()
        .zip(insp.worksheets)
        .map(|(rec, sum)| WorksheetSummaryDto {
            id: rec.id.to_string(),
            sheet_name: rec.sheet_name,
            sheet_index: rec.sheet_index,
            total_rows: rec.total_rows,
            total_cols: rec.total_cols,
            detected_header_row: rec.detected_header_row,
            headerless: rec.headerless,
            preview_headers: sum.preview_headers,
            merged_regions: sum.merged_regions,
        })
        .collect();
    Ok(SourceFileInspectionDto {
        source_file_id: file_rec.id.to_string(),
        file_name: file_rec.file_name,
        canonical_path: file_rec.canonical_path,
        format: file_rec.format,
        sha256: file_rec.sha256,
        byte_size: file_rec.byte_size,
        worksheets,
    })
}

#[tauri::command]
pub fn import_ingest_worksheet(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    workspace_id: String,
    company_id: String,
    source_file_id: String,
    worksheet_id: String,
    header_row_1based: Option<usize>,
) -> Result<IngestionResultDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let co_id = parse_uuid(&company_id, CompanyId::parse)?;
    let sf_id = parse_uuid(&source_file_id, SourceFileId::parse)?;
    let sh_id = parse_uuid(&worksheet_id, WorksheetId::parse)?;

    let repo = ImportRepository::new(&state.engine.db);
    let file_rec = repo
        .get_source_file(sf_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_SF_NOT_FOUND] Source file not found".to_owned())?;
    let sheet_rec = repo
        .get_worksheet(sh_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_SH_NOT_FOUND] Worksheet not found".to_owned())?;

    let (_cancel_guard, cancel) =
        CancelGuard::register(&state.active_cancellations, worksheet_id.clone());
    let op_id = worksheet_id;
    let (job, rep) = state
        .engine
        .ingest_worksheet(
            ws_id,
            co_id,
            &file_rec,
            &sheet_rec,
            header_row_1based,
            &cancel,
            |ev| {
                let _ = app.emit(
                    "opentally://progress",
                    serde_json::json!({
                        "operation_id": op_id,
                        "job_id": ev.job_id,
                        "stage": ev.stage,
                        "processed": ev.processed,
                        "total": ev.total,
                        "message": ev.message
                    }),
                );
            },
        )
        .map_err(to_ipc_err)?;

    Ok(IngestionResultDto {
        import_job_id: job.id.to_string(),
        total_rows: rep.total_rows,
        data_rows: rep.data_rows,
        blank_rows: rep.blank_rows,
        malformed_rows: rep.malformed_rows,
        formula_cells: rep.formula_cells,
        formula_no_cache_cells: rep.formula_no_cache_cells,
        diagnostics: rep
            .diagnostics
            .into_iter()
            .map(|d| CellDiagnosticDto {
                a1_ref: d.cell_ref.a1_ref,
                code: d.code,
                message: d.message,
            })
            .collect(),
    })
}

#[tauri::command]
pub fn source_file_list_rows(
    state: State<'_, AppState>,
    worksheet_id: String,
    offset: usize,
    limit: usize,
) -> Result<Vec<SourceRowDto>, String> {
    let sh_id = parse_uuid(&worksheet_id, WorksheetId::parse)?;
    let rows = ImportRepository::new(&state.engine.db)
        .list_source_rows(sh_id, offset, limit.min(500))
        .map_err(to_ipc_err)?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let parsed_cells: Vec<ingestion::CellValue> =
                serde_json::from_str(&r.cells_json).unwrap_or_default();
            let parsed_diags: Vec<ingestion::CellDiagnostic> =
                serde_json::from_str(&r.diagnostics_json).unwrap_or_default();
            SourceRowDto {
                id: r.id.to_string(),
                row_number: r.row_number,
                status: r.status,
                cells: parsed_cells
                    .into_iter()
                    .map(|c| c.as_display_string().unwrap_or_default())
                    .collect(),
                diagnostics: parsed_diags
                    .into_iter()
                    .map(|d| CellDiagnosticDto {
                        a1_ref: d.cell_ref.a1_ref,
                        code: d.code,
                        message: d.message,
                    })
                    .collect(),
            }
        })
        .collect())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn mapping_save_template(
    state: State<'_, AppState>,
    workspace_id: String,
    name: String,
    description: String,
    worksheet_name: String,
    header_row_1based: Option<usize>,
    headerless: bool,
    date_locale: String,
    number_locale: String,
    default_currency: String,
    default_voucher_type: Option<String>,
    grouping_strategy: String,
    field_mappings: Vec<FieldMappingInputDto>,
) -> Result<MappingTemplateDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let d_loc = match date_locale.as_str() {
        "Mdy" => DateLocale::Mdy,
        "IsoFirst" => DateLocale::IsoFirst,
        _ => DateLocale::Dmy,
    };
    let n_loc = match number_locale.as_str() {
        "CommaDecimal" => NumberLocale::CommaDecimal,
        _ => NumberLocale::DotDecimal,
    };
    let mut mapped = Vec::with_capacity(field_mappings.len());
    for fm in field_mappings {
        let target = parse_target_field(&fm.target)?;
        let source = if let Some(c) = fm.constant_value {
            FieldSource::Constant(c)
        } else {
            FieldSource::Column {
                col_index: fm.col_index,
                col_name: fm.col_name,
            }
        };
        mapped.push(FieldMapping {
            target,
            source,
            transforms: Vec::new(),
            default_value: fm.default_value,
            required: fm.required,
        });
    }

    let spec = MappingSpec {
        worksheet_name,
        header_row_1based,
        headerless,
        date_locale: d_loc,
        number_locale: n_loc,
        default_currency,
        default_voucher_type,
        voucher_type_rules: Vec::new(),
        field_mappings: mapped,
        grouping_strategy,
        grouping_keys: vec![
            TargetField::VoucherType,
            TargetField::VoucherDate,
            TargetField::PartyLedger,
            TargetField::VoucherNumber,
        ],
    };
    let spec_json = serde_json::to_string(&spec).map_err(|e| format!("[ERR_SPEC_JSON] {e}"))?;
    let (tpl, ver) = ImportRepository::new(&state.engine.db)
        .create_mapping_template(ws_id, &name, &description, &spec_json)
        .map_err(to_ipc_err)?;

    Ok(MappingTemplateDto {
        template_id: tpl.id.to_string(),
        version_id: ver.id.to_string(),
        name: tpl.name,
        version_number: ver.version_number,
        spec_json: ver.spec_json,
    })
}

#[tauri::command]
pub fn mapping_list_templates(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<MappingTemplateDto>, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let rows = ImportRepository::new(&state.engine.db)
        .list_mapping_versions(ws_id)
        .map_err(to_ipc_err)?;
    Ok(rows
        .into_iter()
        .map(|(tpl, ver)| MappingTemplateDto {
            template_id: tpl.id.to_string(),
            version_id: ver.id.to_string(),
            name: tpl.name,
            version_number: ver.version_number,
            spec_json: ver.spec_json,
        })
        .collect())
}

#[tauri::command]
pub fn import_run_pipeline(
    state: State<'_, AppState>,
    import_job_id: String,
    mapping_version_id: String,
    grouping_strategy: String,
) -> Result<PipelineResultDto, String> {
    let job_id = parse_uuid(&import_job_id, ImportJobId::parse)?;
    let mv_id = parse_uuid(&mapping_version_id, MappingVersionId::parse)?;

    let imp_repo = ImportRepository::new(&state.engine.db);
    let mut job = imp_repo
        .get_import_job(job_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_JOB_NOT_FOUND] Import job not found".to_owned())?;
    let ver = imp_repo
        .get_mapping_version(mv_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_MV_NOT_FOUND] Mapping version not found".to_owned())?;
    let spec: MappingSpec =
        serde_json::from_str(&ver.spec_json).map_err(|e| format!("[ERR_SPEC_PARSE] {e}"))?;

    let strategy = match grouping_strategy.as_str() {
        "ExactKey" => GroupingStrategy::ExactKey {
            field: TargetField::VoucherNumber,
        },
        "Sequential" => GroupingStrategy::Sequential {
            anchor_fields: vec![TargetField::VoucherNumber, TargetField::VoucherDate],
        },
        "ManualPerRow" => GroupingStrategy::ManualPerRow,
        _ => GroupingStrategy::default(),
    };

    let ctx = build_val_ctx(&state, job.company_id)?;
    let (snap, report) = state
        .engine
        .normalize_group_and_validate(&mut job, Some(mv_id), &spec, &strategy, &ctx)
        .map_err(to_ipc_err)?;

    let issues_db = imp_repo
        .list_validation_issues(job_id)
        .map_err(to_ipc_err)?;
    Ok(PipelineResultDto {
        vouchers: snap.vouchers.iter().map(voucher_to_dto).collect(),
        issues: db_issues_to_dto(issues_db),
        error_count: report.open_blocking_errors,
        warning_count: report.open_warnings,
    })
}

#[tauri::command]
pub fn voucher_list_for_job(
    state: State<'_, AppState>,
    import_job_id: String,
) -> Result<Vec<VoucherDto>, String> {
    let job_id = parse_uuid(&import_job_id, ImportJobId::parse)?;
    let vouchers = load_job_vouchers(&state, job_id)?;
    Ok(vouchers.iter().map(voucher_to_dto).collect())
}

#[tauri::command]
pub fn grouping_split_voucher(
    state: State<'_, AppState>,
    import_job_id: String,
    voucher_id: String,
    split_row_ids: Vec<String>,
) -> Result<Vec<VoucherDto>, String> {
    let job_id = parse_uuid(&import_job_id, ImportJobId::parse)?;
    let vid = parse_uuid(&voucher_id, VoucherId::parse)?;
    let rids: Vec<SourceRowId> = split_row_ids
        .iter()
        .map(|s| parse_uuid(s, SourceRowId::parse))
        .collect::<Result<Vec<_>, _>>()?;

    let job = ImportRepository::new(&state.engine.db)
        .get_import_job(job_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_JOB_NOT_FOUND] Import job not found".to_owned())?;
    let mut vouchers = load_job_vouchers(&state, job_id)?;
    let before = vouchers.clone();
    split_voucher_group(&mut vouchers, vid, &rids).map_err(to_ipc_err)?;
    push_undo_snapshot(&state, job_id, before);
    let ctx = build_val_ctx(&state, job.company_id)?;
    persist_revalidated_vouchers(&state, job_id, &mut vouchers, &ctx)?;
    WorkspaceRepository::new(&state.engine.db)
        .append_audit_event(
            job.workspace_id,
            "grouping",
            &vid.to_string(),
            "grouping.split",
            "operator",
            "Split voucher group manually",
            "{}",
        )
        .map_err(to_ipc_err)?;
    Ok(vouchers.iter().map(voucher_to_dto).collect())
}

#[tauri::command]
pub fn grouping_merge_vouchers(
    state: State<'_, AppState>,
    import_job_id: String,
    target_voucher_id: String,
    source_voucher_ids: Vec<String>,
) -> Result<Vec<VoucherDto>, String> {
    let job_id = parse_uuid(&import_job_id, ImportJobId::parse)?;
    let target_vid = parse_uuid(&target_voucher_id, VoucherId::parse)?;
    let src_vids: Vec<VoucherId> = source_voucher_ids
        .iter()
        .map(|s| parse_uuid(s, VoucherId::parse))
        .collect::<Result<Vec<_>, _>>()?;

    let job = ImportRepository::new(&state.engine.db)
        .get_import_job(job_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_JOB_NOT_FOUND] Import job not found".to_owned())?;
    let mut vouchers = load_job_vouchers(&state, job_id)?;
    let before = vouchers.clone();
    merge_voucher_groups(&mut vouchers, target_vid, &src_vids).map_err(to_ipc_err)?;
    push_undo_snapshot(&state, job_id, before);
    let ctx = build_val_ctx(&state, job.company_id)?;
    persist_revalidated_vouchers(&state, job_id, &mut vouchers, &ctx)?;
    WorkspaceRepository::new(&state.engine.db)
        .append_audit_event(
            job.workspace_id,
            "grouping",
            &target_vid.to_string(),
            "grouping.merged",
            "operator",
            "Merged voucher groups manually",
            "{}",
        )
        .map_err(to_ipc_err)?;
    Ok(vouchers.iter().map(voucher_to_dto).collect())
}

#[tauri::command]
pub fn voucher_update_inline(
    state: State<'_, AppState>,
    workspace_id: String,
    import_job_id: String,
    input: VoucherInlineEditInputDto,
) -> Result<VoucherMutationResultDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let job_id = parse_uuid(&import_job_id, ImportJobId::parse)?;
    let vid = parse_uuid(&input.voucher_id, VoucherId::parse)?;

    let vtype = VoucherType::parse(&input.voucher_type).ok_or_else(|| {
        format!(
            "[ERR_VCH_TYPE] Unsupported voucher type '{}'",
            input.voucher_type
        )
    })?;
    let vdate = NaiveDate::parse_from_str(input.voucher_date.trim(), "%Y-%m-%d")
        .map_err(|e| format!("[ERR_VCH_DATE] Invalid date '{}': {e}", input.voucher_date))?;

    let imp_repo = ImportRepository::new(&state.engine.db);
    let job = imp_repo
        .get_import_job(job_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_JOB_NOT_FOUND] Import job not found".to_owned())?;

    let mut vouchers = load_job_vouchers(&state, job_id)?;
    let before = vouchers.clone();
    let idx = vouchers
        .iter()
        .position(|v| v.id == vid)
        .ok_or_else(|| "[ERR_VCH_NOT_FOUND] Voucher not found".to_owned())?;

    if vouchers[idx].posting_state != PostingState::Unposted {
        return Err("[ERR_VCH_LOCKED] Only Unposted vouchers can be edited inline".to_owned());
    }

    let cur = vouchers[idx].currency.clone();
    let existing_entries = &vouchers[idx].entries;
    let default_rows = vouchers[idx].provenance.source_row_ids.clone();
    let mut new_entries = Vec::with_capacity(input.entries.len());
    for entry_in in &input.entries {
        let ledger_trimmed = entry_in.ledger_name.trim();
        if ledger_trimmed.is_empty() {
            return Err("[ERR_EMPTY_LEDGER] Ledger name cannot be empty".to_owned());
        }
        let dir = match entry_in.direction.trim().to_ascii_lowercase().as_str() {
            "debit" | "dr" => EntryDirection::Debit,
            "credit" | "cr" => EntryDirection::Credit,
            _ => {
                return Err(format!(
                    "[ERR_ENTRY_DIR] Invalid entry direction '{}'",
                    entry_in.direction
                ))
            }
        };
        let amt =
            Money::parse_decimal_str(entry_in.amount.trim(), cur.clone()).map_err(to_ipc_err)?;
        if amt.is_zero() || amt.is_negative() {
            return Err("[ERR_ENTRY_AMT] Entry amount must be strictly positive".to_owned());
        }
        let eid = match entry_in.id.as_deref() {
            Some(raw) if !raw.trim().is_empty() => parse_uuid(raw, VoucherEntryId::parse)?,
            _ => VoucherEntryId::new(),
        };
        let prev = existing_entries.iter().find(|e| e.id == eid);
        let match_status = prev
            .filter(|e| e.ledger.ledger_name == ledger_trimmed)
            .map(|e| e.ledger.match_status)
            .unwrap_or(MasterMatchStatus::Unresolved);
        new_entries.push(VoucherEntry {
            id: eid,
            ledger: LedgerReference {
                ledger_name: ledger_trimmed.to_owned(),
                master_id: prev
                    .filter(|e| e.ledger.ledger_name == ledger_trimmed)
                    .and_then(|e| e.ledger.master_id),
                match_status,
            },
            direction: dir,
            amount: amt,
            is_party_line: entry_in.is_party_line,
            bill_allocations: prev.map(|e| e.bill_allocations.clone()).unwrap_or_default(),
            cost_centre_allocations: prev
                .map(|e| e.cost_centre_allocations.clone())
                .unwrap_or_default(),
            source_row_ids: prev
                .map(|e| e.source_row_ids.clone())
                .unwrap_or_else(|| default_rows.clone()),
        });
    }

    let v = &mut vouchers[idx];
    v.voucher_type = vtype;
    v.voucher_date = vdate;
    v.voucher_number = input.voucher_number.trim().to_owned();
    v.reference = input.reference.trim().to_owned();
    v.party_ledger = input
        .party_ledger
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(LedgerReference::unresolved);
    v.narration = input.narration.trim().to_owned();
    v.entries = new_entries;
    v.validation_state = ValidationState::Pending;

    push_undo_snapshot(&state, job_id, before);
    let ctx = build_val_ctx(&state, job.company_id)?;
    persist_revalidated_vouchers(&state, job_id, &mut vouchers, &ctx)?;
    WorkspaceRepository::new(&state.engine.db)
        .append_audit_event(
            ws_id,
            "voucher",
            &vid.to_string(),
            "voucher.inline_edited",
            "operator",
            &format!(
                "Edited voucher {} {} inline",
                vtype.as_str(),
                input.voucher_number
            ),
            "{}",
        )
        .map_err(to_ipc_err)?;

    let issues = db_issues_to_dto(
        imp_repo
            .list_validation_issues(job_id)
            .map_err(to_ipc_err)?,
    );
    let (can_undo, can_redo) = undo_flags(&state, job_id);
    Ok(VoucherMutationResultDto {
        vouchers: vouchers.iter().map(voucher_to_dto).collect(),
        issues,
        modified_count: 1,
        can_undo,
        can_redo,
    })
}

#[tauri::command]
pub fn voucher_bulk_edit(
    state: State<'_, AppState>,
    workspace_id: String,
    import_job_id: String,
    voucher_ids: Vec<String>,
    operation: BulkEditOperationDto,
) -> Result<VoucherMutationResultDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let job_id = parse_uuid(&import_job_id, ImportJobId::parse)?;
    let target_ids: BTreeSet<VoucherId> = voucher_ids
        .iter()
        .map(|s| parse_uuid(s, VoucherId::parse))
        .collect::<Result<BTreeSet<_>, _>>()?;

    let imp_repo = ImportRepository::new(&state.engine.db);
    let job = imp_repo
        .get_import_job(job_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_JOB_NOT_FOUND] Import job not found".to_owned())?;

    let mut vouchers = load_job_vouchers(&state, job_id)?;
    let before = vouchers.clone();
    let mut modified_count = 0usize;

    let round_cfg = match &operation {
        BulkEditOperationDto::ApplyRoundOff {
            ledger_name,
            max_tolerance,
        } => {
            let tol = Decimal::from_str(max_tolerance.trim()).map_err(|e| {
                format!("[ERR_ROUND_TOLERANCE] Invalid decimal tolerance '{max_tolerance}': {e}")
            })?;
            Some(RoundOffConfig {
                enabled: true,
                ledger_name: ledger_name.trim().to_owned(),
                max_tolerance: tol,
            })
        }
        _ => None,
    };

    for v in &mut vouchers {
        if (!target_ids.is_empty() && !target_ids.contains(&v.id))
            || v.posting_state != PostingState::Unposted
        {
            continue;
        }
        let mut changed = false;
        match &operation {
            BulkEditOperationDto::ReplaceLedger { from, to } => {
                let from_t = from.trim();
                let to_t = to.trim();
                if from_t.is_empty() || to_t.is_empty() {
                    return Err(
                        "[ERR_EMPTY_LEDGER] Both source and target ledger names are required"
                            .to_owned(),
                    );
                }
                if let Some(p) = &mut v.party_ledger {
                    if p.ledger_name.eq_ignore_ascii_case(from_t) {
                        *p = LedgerReference::unresolved(to_t);
                        changed = true;
                    }
                }
                for e in &mut v.entries {
                    if e.ledger.ledger_name.eq_ignore_ascii_case(from_t) {
                        e.ledger = LedgerReference::unresolved(to_t);
                        changed = true;
                    }
                }
            }
            BulkEditOperationDto::SetVoucherType { voucher_type } => {
                let parsed = VoucherType::parse(voucher_type).ok_or_else(|| {
                    format!("[ERR_VCH_TYPE] Unsupported voucher type '{voucher_type}'")
                })?;
                if v.voucher_type != parsed {
                    v.voucher_type = parsed;
                    changed = true;
                }
            }
            BulkEditOperationDto::FindReplaceNarration { find, replace } => {
                if !find.is_empty() && v.narration.contains(find.as_str()) {
                    v.narration = v.narration.replace(find.as_str(), replace.as_str());
                    changed = true;
                }
            }
            BulkEditOperationDto::ApplyRoundOff { .. } => {
                if let Some(cfg) = &round_cfg {
                    if apply_voucher_round_off(v, cfg).map_err(to_ipc_err)? {
                        changed = true;
                    }
                }
            }
        }
        if changed {
            v.validation_state = ValidationState::Pending;
            modified_count += 1;
        }
    }

    if modified_count > 0 {
        push_undo_snapshot(&state, job_id, before);
        let ctx = build_val_ctx(&state, job.company_id)?;
        persist_revalidated_vouchers(&state, job_id, &mut vouchers, &ctx)?;
        WorkspaceRepository::new(&state.engine.db)
            .append_audit_event(
                ws_id,
                "voucher_batch",
                &job_id.to_string(),
                "voucher.bulk_edited",
                "operator",
                &format!("Bulk edited {modified_count} voucher(s)"),
                "{}",
            )
            .map_err(to_ipc_err)?;
    }

    let issues = db_issues_to_dto(
        imp_repo
            .list_validation_issues(job_id)
            .map_err(to_ipc_err)?,
    );
    let (can_undo, can_redo) = undo_flags(&state, job_id);
    Ok(VoucherMutationResultDto {
        vouchers: vouchers.iter().map(voucher_to_dto).collect(),
        issues,
        modified_count,
        can_undo,
        can_redo,
    })
}

#[tauri::command]
pub fn voucher_undo(
    state: State<'_, AppState>,
    workspace_id: String,
    import_job_id: String,
) -> Result<VoucherMutationResultDto, String> {
    voucher_undo_or_redo(state, workspace_id, import_job_id, true)
}

#[tauri::command]
pub fn voucher_redo(
    state: State<'_, AppState>,
    workspace_id: String,
    import_job_id: String,
) -> Result<VoucherMutationResultDto, String> {
    voucher_undo_or_redo(state, workspace_id, import_job_id, false)
}

fn voucher_undo_or_redo(
    state: State<'_, AppState>,
    workspace_id: String,
    import_job_id: String,
    is_undo: bool,
) -> Result<VoucherMutationResultDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let job_id = parse_uuid(&import_job_id, ImportJobId::parse)?;
    let imp_repo = ImportRepository::new(&state.engine.db);
    let job = imp_repo
        .get_import_job(job_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_JOB_NOT_FOUND] Import job not found".to_owned())?;
    let current = load_job_vouchers(&state, job_id)?;

    let mut restored = {
        let mut guard = state
            .undo_history
            .lock()
            .map_err(|_| "[ERR_LOCK] Undo stack mutex poisoned".to_owned())?;
        let (undo, redo) = guard.entry(job_id).or_default();
        if is_undo {
            let prev = undo
                .pop()
                .ok_or_else(|| "[ERR_NO_UNDO] Nothing to undo".to_owned())?;
            redo.push(current);
            prev
        } else {
            let next = redo
                .pop()
                .ok_or_else(|| "[ERR_NO_REDO] Nothing to redo".to_owned())?;
            undo.push(current);
            next
        }
    };

    let ctx = build_val_ctx(&state, job.company_id)?;
    persist_revalidated_vouchers(&state, job_id, &mut restored, &ctx)?;
    WorkspaceRepository::new(&state.engine.db)
        .append_audit_event(
            ws_id,
            "voucher_batch",
            &job_id.to_string(),
            if is_undo {
                "voucher.undo"
            } else {
                "voucher.redo"
            },
            "operator",
            if is_undo {
                "Reverted voucher edits via Undo"
            } else {
                "Reapplied voucher edits via Redo"
            },
            "{}",
        )
        .map_err(to_ipc_err)?;

    let issues = db_issues_to_dto(
        imp_repo
            .list_validation_issues(job_id)
            .map_err(to_ipc_err)?,
    );
    let (can_undo, can_redo) = undo_flags(&state, job_id);
    Ok(VoucherMutationResultDto {
        vouchers: restored.iter().map(voucher_to_dto).collect(),
        issues,
        modified_count: restored.len(),
        can_undo,
        can_redo,
    })
}

#[tauri::command]
pub fn presets_list(headers: Option<Vec<String>>) -> Vec<PresetMatch> {
    let hdrs = headers.unwrap_or_default();
    match_presets_against_headers(&hdrs)
}

#[tauri::command]
pub fn template_export_portable(
    name: String,
    description: String,
    category: String,
    spec_json: String,
    narration_rules: Vec<NarrationRule>,
    dest_path: String,
) -> Result<String, String> {
    let spec: MappingSpec = serde_json::from_str(&spec_json)
        .map_err(|e| format!("[ERR_SPEC_PARSE] Invalid mapping spec JSON: {e}"))?;
    let pkg = PortableTemplatePackage {
        schema_version: "1.0".to_owned(),
        name: name.trim().to_owned(),
        description: description.trim().to_owned(),
        category,
        spec,
        narration_rules,
    };
    let json = serialize_portable_template(&pkg).map_err(to_ipc_err)?;
    std::fs::write(dest_path.trim(), json.as_bytes())
        .map_err(|e| format!("[ERR_TEMPLATE_WRITE] Failed writing portable template: {e}"))?;
    Ok(dest_path)
}

#[tauri::command]
pub fn template_import_portable(
    state: State<'_, AppState>,
    workspace_id: String,
    file_path: String,
) -> Result<ImportedPortableTemplateDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let raw = std::fs::read_to_string(file_path.trim())
        .map_err(|e| format!("[ERR_TEMPLATE_READ] Failed reading portable template: {e}"))?;
    let pkg = parse_portable_template(&raw).map_err(to_ipc_err)?;
    let spec_json = serde_json::to_string(&pkg.spec).map_err(|e| format!("[ERR_SPEC_JSON] {e}"))?;
    let (tpl, ver) = ImportRepository::new(&state.engine.db)
        .create_mapping_template(ws_id, &pkg.name, &pkg.description, &spec_json)
        .map_err(to_ipc_err)?;
    WorkspaceRepository::new(&state.engine.db)
        .append_audit_event(
            ws_id,
            "mapping_template",
            &tpl.id.to_string(),
            "mapping.portable_imported",
            "operator",
            &format!("Imported portable template '{}'", tpl.name),
            "{}",
        )
        .map_err(to_ipc_err)?;
    Ok(ImportedPortableTemplateDto {
        template: MappingTemplateDto {
            template_id: tpl.id.to_string(),
            version_id: ver.id.to_string(),
            name: tpl.name,
            version_number: ver.version_number,
            spec_json: ver.spec_json,
        },
        category: pkg.category,
        narration_rules: pkg.narration_rules,
    })
}

#[tauri::command]
pub fn bank_apply_narration_rules(
    state: State<'_, AppState>,
    workspace_id: String,
    import_job_id: String,
    bank_ledger_name: String,
    rules: Vec<NarrationRule>,
) -> Result<VoucherMutationResultDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let job_id = parse_uuid(&import_job_id, ImportJobId::parse)?;
    let bank_trimmed = bank_ledger_name.trim();
    if bank_trimmed.is_empty() {
        return Err("[ERR_BANK_LEDGER] Bank ledger name is required".to_owned());
    }

    let imp_repo = ImportRepository::new(&state.engine.db);
    let job = imp_repo
        .get_import_job(job_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_JOB_NOT_FOUND] Import job not found".to_owned())?;

    let mut vouchers = load_job_vouchers(&state, job_id)?;
    let before = vouchers.clone();
    let mut modified_count = 0usize;

    for v in &mut vouchers {
        if v.posting_state != PostingState::Unposted || v.entries.is_empty() {
            continue;
        }
        // Determine whether transaction is a bank withdrawal (Debit non-bank leg / Credit bank) or deposit
        let first_dir = v.entries[0].direction;
        let is_debit_outflow = if v.entries.len() == 1 {
            first_dir == EntryDirection::Debit
        } else {
            v.entries.iter().any(|e| {
                !e.ledger.ledger_name.eq_ignore_ascii_case(bank_trimmed)
                    && e.direction == EntryDirection::Debit
            })
        };

        let Some(matched) = evaluate_narration_rules(&v.narration, is_debit_outflow, &rules) else {
            continue;
        };

        if let Some(parsed_vtype) = VoucherType::parse(&matched.voucher_type) {
            v.voucher_type = parsed_vtype;
        }
        if v.entries.len() == 1 {
            let amt = v.entries[0].amount.clone();
            let counterparty_dir = v.entries[0].direction;
            v.entries[0].ledger = LedgerReference::unresolved(&matched.ledger_name);
            v.entries[0].is_party_line = true;
            v.entries.push(VoucherEntry {
                id: VoucherEntryId::new(),
                ledger: LedgerReference::unresolved(bank_trimmed),
                direction: counterparty_dir.opposite(),
                amount: amt,
                is_party_line: false,
                bill_allocations: Vec::new(),
                cost_centre_allocations: Vec::new(),
                source_row_ids: v.provenance.source_row_ids.clone(),
            });
        } else {
            for e in &mut v.entries {
                if !e.ledger.ledger_name.eq_ignore_ascii_case(bank_trimmed) {
                    e.ledger = LedgerReference::unresolved(&matched.ledger_name);
                }
            }
        }
        v.party_ledger = Some(LedgerReference::unresolved(&matched.ledger_name));
        v.grouping_explanation = format!(
            "{} | NarrationRule({})",
            v.grouping_explanation, matched.rule_name
        );
        v.validation_state = ValidationState::Pending;
        modified_count += 1;
    }

    if modified_count > 0 {
        push_undo_snapshot(&state, job_id, before);
        let ctx = build_val_ctx(&state, job.company_id)?;
        persist_revalidated_vouchers(&state, job_id, &mut vouchers, &ctx)?;
        WorkspaceRepository::new(&state.engine.db)
            .append_audit_event(
                ws_id,
                "voucher_batch",
                &job_id.to_string(),
                "bank.narration_rules_applied",
                "operator",
                &format!("Applied narration rules to {modified_count} voucher(s)"),
                "{}",
            )
            .map_err(to_ipc_err)?;
    }

    let issues = db_issues_to_dto(
        imp_repo
            .list_validation_issues(job_id)
            .map_err(to_ipc_err)?,
    );
    let (can_undo, can_redo) = undo_flags(&state, job_id);
    Ok(VoucherMutationResultDto {
        vouchers: vouchers.iter().map(voucher_to_dto).collect(),
        issues,
        modified_count,
        can_undo,
        can_redo,
    })
}

#[tauri::command]
pub fn bank_verify_running_balance(
    state: State<'_, AppState>,
    worksheet_id: String,
    debit_col: Option<usize>,
    credit_col: Option<usize>,
    balance_col: usize,
    number_locale: String,
) -> Result<Vec<RunningBalanceDiscrepancy>, String> {
    let sh_id = parse_uuid(&worksheet_id, WorksheetId::parse)?;
    let n_loc = if number_locale == "CommaDecimal" {
        NumberLocale::CommaDecimal
    } else {
        NumberLocale::DotDecimal
    };

    let imp_repo = ImportRepository::new(&state.engine.db);
    let mut rows_input = Vec::new();
    let mut offset = 0usize;
    loop {
        let page = imp_repo
            .list_source_rows(sh_id, offset, 2000)
            .map_err(to_ipc_err)?;
        if page.is_empty() {
            break;
        }
        offset += page.len();
        for r in page {
            if r.status != "Data" {
                continue;
            }
            let cells: Vec<ingestion::CellValue> =
                serde_json::from_str(&r.cells_json).unwrap_or_default();
            let parse_col = |col: Option<usize>| -> Option<Decimal> {
                let raw = col
                    .and_then(|idx| cells.get(idx))
                    .and_then(|c| c.as_display_string())?;
                parse_decimal_value(&raw, n_loc).ok()
            };
            rows_input.push((
                r.row_number,
                parse_col(debit_col),
                parse_col(credit_col),
                parse_col(Some(balance_col)),
            ));
        }
    }

    Ok(verify_bank_running_balances(&rows_input))
}

#[tauri::command]
pub fn validation_bulk_acknowledge_warnings(
    state: State<'_, AppState>,
    workspace_id: String,
    import_job_id: String,
    code_filter: Option<String>,
    note: String,
) -> Result<usize, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let job_id = parse_uuid(&import_job_id, ImportJobId::parse)?;
    let issues = ImportRepository::new(&state.engine.db)
        .list_validation_issues(job_id)
        .map_err(to_ipc_err)?;

    let mut count = 0usize;
    for issue in issues {
        if issue.severity != "Warning" || issue.resolution_status != "Open" {
            continue;
        }
        if let Some(code) = code_filter
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if issue.code != code {
                continue;
            }
        }
        state
            .engine
            .resolve_validation_issue(
                ws_id,
                job_id,
                issue.id,
                ResolutionStatus::AcknowledgedWarning,
                "operator",
                &note,
            )
            .map_err(to_ipc_err)?;
        count += 1;
    }

    if count > 0 {
        WorkspaceRepository::new(&state.engine.db)
            .append_audit_event(
                ws_id,
                "validation",
                &job_id.to_string(),
                "validation.bulk_acknowledged",
                "operator",
                &format!("Bulk acknowledged {count} open warning(s)"),
                "{}",
            )
            .map_err(to_ipc_err)?;
    }

    Ok(count)
}

#[tauri::command]
pub fn operation_cancel(state: State<'_, AppState>, operation_id: String) -> Result<bool, String> {
    let guard = state
        .active_cancellations
        .lock()
        .map_err(|_| "[ERR_LOCK] Cancellation registry poisoned".to_owned())?;
    if let Some(tok) = guard.get(operation_id.trim()) {
        tok.cancel();
        return Ok(true);
    }
    Ok(false)
}

#[tauri::command]
pub fn tally_translate_line_errors(line_errors: Vec<String>) -> Vec<TranslatedTallyErrorDto> {
    translate_line_errors(&line_errors)
        .into_iter()
        .map(|t| TranslatedTallyErrorDto {
            raw: t.raw,
            category: t.category,
            summary: t.summary,
            suggested_fix: t.suggested_fix,
        })
        .collect()
}

#[tauri::command]
pub fn validation_list_issues(
    state: State<'_, AppState>,
    import_job_id: String,
) -> Result<Vec<ValidationIssueDto>, String> {
    let job_id = parse_uuid(&import_job_id, ImportJobId::parse)?;
    let recs = ImportRepository::new(&state.engine.db)
        .list_validation_issues(job_id)
        .map_err(to_ipc_err)?;
    Ok(db_issues_to_dto(recs))
}

#[tauri::command]
pub fn validation_resolve_issue(
    state: State<'_, AppState>,
    workspace_id: String,
    import_job_id: String,
    issue_id: String,
    new_status: String,
    note: String,
) -> Result<(), String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let job_id = parse_uuid(&import_job_id, ImportJobId::parse)?;
    let iid = parse_uuid(&issue_id, ValidationIssueId::parse)?;
    let status = match new_status.as_str() {
        "Resolved" => ResolutionStatus::Resolved,
        "AcknowledgedWarning" => ResolutionStatus::AcknowledgedWarning,
        _ => return Err("[ERR_ISSUE_STATUS] Invalid resolution status".to_owned()),
    };
    state
        .engine
        .resolve_validation_issue(ws_id, job_id, iid, status, "operator", &note)
        .map_err(to_ipc_err)
}

#[tauri::command]
pub fn master_list(
    state: State<'_, AppState>,
    company_id: String,
) -> Result<Vec<MasterDto>, String> {
    let co_id = parse_uuid(&company_id, CompanyId::parse)?;
    let masters = state.engine.load_masters(co_id).map_err(to_ipc_err)?;
    Ok(masters
        .into_iter()
        .map(|m| MasterDto {
            id: m.id.to_string(),
            company_id: m.company_id.to_string(),
            kind: m.kind.as_str().to_owned(),
            name: m.name,
            parent_name: m.parent_name,
            source: format!("{:?}", m.source),
        })
        .collect())
}

#[tauri::command]
pub fn master_import_csv(
    state: State<'_, AppState>,
    company_id: String,
    csv_path: String,
) -> Result<Vec<MasterDto>, String> {
    let co_id = parse_uuid(&company_id, CompanyId::parse)?;
    let (canonical, _, _, _) =
        ingestion::validate_and_identify_file(&csv_path).map_err(to_ipc_err)?;
    let bytes = std::fs::read(&canonical).map_err(|e| format!("[ERR_MASTER_READ] {e}"))?;
    let imported = import_masters_from_csv(co_id, &bytes).map_err(to_ipc_err)?;
    state
        .engine
        .store_master_list(co_id, &imported)
        .map_err(to_ipc_err)?;
    master_list(state, company_id)
}

#[tauri::command]
pub fn master_analyze_job_ledgers(
    state: State<'_, AppState>,
    company_id: String,
    import_job_id: String,
) -> Result<Vec<MasterMatchSuggestionDto>, String> {
    let co_id = parse_uuid(&company_id, CompanyId::parse)?;
    let job_id = parse_uuid(&import_job_id, ImportJobId::parse)?;
    let catalog = state.engine.load_masters(co_id).map_err(to_ipc_err)?;
    let vouchers = load_job_vouchers(&state, job_id)?;

    let mut unique_names = BTreeSet::new();
    for v in &vouchers {
        for e in &v.entries {
            if !e.ledger.ledger_name.trim().is_empty() {
                unique_names.insert(e.ledger.ledger_name.trim().to_owned());
            }
        }
    }

    let mut out = Vec::new();
    for name in unique_names {
        let (outcome_str, candidates) = match match_master_name(MasterKind::Ledger, &name, &catalog)
        {
            MatchOutcome::Exact(m) => (
                "Exact".to_owned(),
                vec![MasterCandidateDto {
                    master_id: m.id.to_string(),
                    master_name: m.name,
                    parent_name: m.parent_name,
                    score_bps: 10000,
                }],
            ),
            MatchOutcome::FuzzyCandidates(cands) => (
                "FuzzyCandidates".to_owned(),
                cands
                    .into_iter()
                    .map(|c| MasterCandidateDto {
                        master_id: c.master.id.to_string(),
                        master_name: c.master.name,
                        parent_name: c.master.parent_name,
                        score_bps: c.score_bps,
                    })
                    .collect(),
            ),
            MatchOutcome::Ambiguous(ms) => (
                "Ambiguous".to_owned(),
                ms.into_iter()
                    .map(|m| MasterCandidateDto {
                        master_id: m.id.to_string(),
                        master_name: m.name,
                        parent_name: m.parent_name,
                        score_bps: 10000,
                    })
                    .collect(),
            ),
            MatchOutcome::Missing => ("Missing".to_owned(), Vec::new()),
        };
        out.push(MasterMatchSuggestionDto {
            source_ledger_name: name,
            outcome: outcome_str,
            candidates,
        });
    }
    Ok(out)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn master_approve_mapping(
    state: State<'_, AppState>,
    workspace_id: String,
    company_id: String,
    import_job_id: String,
    source_ledger_name: String,
    target_ledger_name: String,
    master_id: Option<String>,
    propose_parent_group: Option<String>,
) -> Result<Vec<VoucherDto>, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let co_id = parse_uuid(&company_id, CompanyId::parse)?;
    let job_id = parse_uuid(&import_job_id, ImportJobId::parse)?;

    let resolved_master_id = if let Some(mid) = master_id {
        Some(parse_uuid(&mid, MasterId::parse)?)
    } else if let Some(parent_group) = &propose_parent_group {
        let new_m = MasterEntity {
            id: MasterId::new(),
            company_id: co_id,
            kind: MasterKind::Ledger,
            name: target_ledger_name.clone(),
            parent_name: Some(parent_group.clone()),
            source: MasterSource::ProposedCreation,
        };
        state
            .engine
            .store_master_list(co_id, std::slice::from_ref(&new_m))
            .map_err(to_ipc_err)?;
        Some(new_m.id)
    } else {
        None
    };

    let mut vouchers = load_job_vouchers(&state, job_id)?;
    for v in &mut vouchers {
        if let Some(p) = &mut v.party_ledger {
            if p.ledger_name
                .trim()
                .eq_ignore_ascii_case(source_ledger_name.trim())
            {
                p.ledger_name = target_ledger_name.clone();
                p.master_id = resolved_master_id;
                p.match_status = if propose_parent_group.is_some() {
                    MasterMatchStatus::ProposedCreation
                } else {
                    MasterMatchStatus::FuzzyApproved
                };
            }
        }
        for e in &mut v.entries {
            if e.ledger
                .ledger_name
                .trim()
                .eq_ignore_ascii_case(source_ledger_name.trim())
            {
                e.ledger.ledger_name = target_ledger_name.clone();
                e.ledger.master_id = resolved_master_id;
                e.ledger.match_status = if propose_parent_group.is_some() {
                    MasterMatchStatus::ProposedCreation
                } else {
                    MasterMatchStatus::FuzzyApproved
                };
            }
        }
    }

    let ctx = build_val_ctx(&state, co_id)?;
    persist_revalidated_vouchers(&state, job_id, &mut vouchers, &ctx)?;
    WorkspaceRepository::new(&state.engine.db)
        .append_audit_event(
            ws_id,
            "master_match",
            &job_id.to_string(),
            "master.mapping_approved",
            "operator",
            &format!(
                "Approved ledger mapping '{}' -> '{}'",
                source_ledger_name, target_ledger_name
            ),
            "{}",
        )
        .map_err(to_ipc_err)?;
    Ok(vouchers.iter().map(voucher_to_dto).collect())
}

#[tauri::command]
pub fn batch_create(
    state: State<'_, AppState>,
    workspace_id: String,
    company_id: String,
    import_job_id: String,
    name: String,
) -> Result<BatchDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let co_id = parse_uuid(&company_id, CompanyId::parse)?;
    let job_id = parse_uuid(&import_job_id, ImportJobId::parse)?;

    let vouchers = load_job_vouchers(&state, job_id)?;
    let issues_db = ImportRepository::new(&state.engine.db)
        .list_validation_issues(job_id)
        .map_err(to_ipc_err)?;
    let report = ValidationReport::from_issues(db_issues_to_domain(&issues_db));
    let batch = state
        .engine
        .create_and_prepare_batch(
            ws_id,
            co_id,
            Some(job_id),
            &name,
            &GroupingStrategy::default(),
            &vouchers,
            &report,
        )
        .map_err(to_ipc_err)?;

    Ok(BatchDto {
        id: batch.id.to_string(),
        workspace_id: batch.workspace_id.to_string(),
        company_id: batch.company_id.to_string(),
        import_job_id: batch.import_job_id.map(|j| j.to_string()),
        name: batch.name,
        state: batch.state,
        total_vouchers: batch.total_vouchers,
        total_debit: batch.total_debit,
        total_credit: batch.total_credit,
        currency: batch.currency,
        created_at: batch.created_at,
        updated_at: batch.updated_at,
    })
}

#[tauri::command]
pub fn batch_list(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<BatchDto>, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let batches = BatchPostingRepository::new(&state.engine.db)
        .list_batches(ws_id)
        .map_err(to_ipc_err)?;
    Ok(batches
        .into_iter()
        .map(|b| BatchDto {
            id: b.id.to_string(),
            workspace_id: b.workspace_id.to_string(),
            company_id: b.company_id.to_string(),
            import_job_id: b.import_job_id.map(|j| j.to_string()),
            name: b.name,
            state: b.state,
            total_vouchers: b.total_vouchers,
            total_debit: b.total_debit,
            total_credit: b.total_credit,
            currency: b.currency,
            created_at: b.created_at,
            updated_at: b.updated_at,
        })
        .collect())
}

#[tauri::command]
pub fn batch_approve(
    state: State<'_, AppState>,
    workspace_id: String,
    batch_id: String,
    warnings_acknowledged: bool,
    approved_by: String,
    notes: String,
) -> Result<BatchDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let bid = parse_uuid(&batch_id, BatchId::parse)?;
    let batch = BatchPostingRepository::new(&state.engine.db)
        .get_batch(bid)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_BATCH_NOT_FOUND] Batch not found".to_owned())?;

    let report = if let Some(job_id) = batch.import_job_id {
        let recs = ImportRepository::new(&state.engine.db)
            .list_validation_issues(job_id)
            .map_err(to_ipc_err)?;
        ValidationReport::from_issues(db_issues_to_domain(&recs))
    } else {
        ValidationReport::from_issues(Vec::new())
    };

    let approved = state
        .engine
        .approve_batch(
            ws_id,
            bid,
            &report,
            warnings_acknowledged,
            &approved_by,
            &notes,
        )
        .map_err(to_ipc_err)?;

    Ok(BatchDto {
        id: approved.id.to_string(),
        workspace_id: approved.workspace_id.to_string(),
        company_id: approved.company_id.to_string(),
        import_job_id: approved.import_job_id.map(|j| j.to_string()),
        name: approved.name,
        state: approved.state,
        total_vouchers: approved.total_vouchers,
        total_debit: approved.total_debit,
        total_credit: approved.total_credit,
        currency: approved.currency,
        created_at: approved.created_at,
        updated_at: approved.updated_at,
    })
}

#[tauri::command]
pub fn batch_export(
    state: State<'_, AppState>,
    workspace_id: String,
    batch_id: String,
    dest_path: String,
    format: String,
    scope: String,
) -> Result<ExportResultDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let bid = parse_uuid(&batch_id, BatchId::parse)?;

    let batch = BatchPostingRepository::new(&state.engine.db)
        .get_batch(bid)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_BATCH_NOT_FOUND] Batch not found".to_owned())?;
    let company = WorkspaceRepository::new(&state.engine.db)
        .get_company(batch.company_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_COMPANY_NOT_FOUND] Company not found".to_owned())?;
    let masters: Vec<MasterEntity> = state
        .engine
        .load_masters(batch.company_id)
        .map_err(to_ipc_err)?
        .into_iter()
        .filter(|m| m.source == MasterSource::ProposedCreation)
        .collect();
    let v_recs = ImportRepository::new(&state.engine.db)
        .list_vouchers_for_batch(bid)
        .map_err(to_ipc_err)?;
    let vouchers: Vec<CanonicalVoucher> = v_recs
        .into_iter()
        .map(|r| serde_json::from_str(&r.payload_json).map_err(|e| format!("[ERR_VCH_JSON] {e}")))
        .collect::<Result<Vec<_>, _>>()?;

    let fmt = match format.as_str() {
        "TallyJson" => ExportFormat::TallyJson,
        "AuditCsv" => ExportFormat::AuditCsv,
        _ => ExportFormat::TallyXml,
    };
    let sc = match scope.as_str() {
        "MastersOnly" => ExportScope::MastersOnly,
        "VouchersOnly" => ExportScope::VouchersOnly,
        _ => ExportScope::FullBatch,
    };

    let res = state
        .engine
        .export_approved_batch(
            ws_id,
            bid,
            &dest_path,
            &company.tally_company_name,
            &masters,
            &vouchers,
            fmt,
            &sc,
            TallyReleaseProfile::TallyPrime1To6,
        )
        .map_err(to_ipc_err)?;

    Ok(ExportResultDto {
        file_path: res.file_path,
        sha256: res.sha256,
        byte_size: res.byte_size,
        record_count: res.record_count,
        format: format!("{:?}", res.format),
        preview_excerpt: res.preview_excerpt,
    })
}

#[tauri::command]
pub fn tally_connection_list(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<TallyConnectionDto>, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let conns = WorkspaceRepository::new(&state.engine.db)
        .list_connections(ws_id)
        .map_err(to_ipc_err)?;
    Ok(conns
        .into_iter()
        .map(|c| TallyConnectionDto {
            id: Some(c.id.to_string()),
            workspace_id: c.workspace_id.to_string(),
            name: c.name,
            host: c.host,
            port: c.port,
            use_tls: c.use_tls,
            allow_lan: c.allow_lan,
            lan_warning_acknowledged: c.lan_warning_acknowledged,
            release_profile: c.release_profile,
            connect_timeout_ms: c.connect_timeout_ms,
            request_timeout_ms: c.request_timeout_ms,
        })
        .collect())
}

#[tauri::command]
pub fn tally_connection_save(
    state: State<'_, AppState>,
    input: TallyConnectionDto,
) -> Result<TallyConnectionDto, String> {
    let ws_id = parse_uuid(&input.workspace_id, WorkspaceId::parse)?;
    let id = match &input.id {
        Some(raw) if !raw.trim().is_empty() => parse_uuid(raw, ConnectionId::parse)?,
        _ => ConnectionId::new(),
    };
    let profile = TallyReleaseProfile::parse(&input.release_profile);
    let endpoint = EndpointConfig {
        host: input.host.clone(),
        port: input.port,
        use_tls: input.use_tls,
        allow_lan: input.allow_lan,
        lan_warning_acknowledged: input.lan_warning_acknowledged,
        release_profile: profile,
        connect_timeout_ms: input.connect_timeout_ms,
        request_timeout_ms: input.request_timeout_ms,
    };
    endpoint.validate().map_err(to_ipc_err)?;

    let now = Utc::now().to_rfc3339();
    let rec = TallyConnectionRecord {
        id,
        workspace_id: ws_id,
        name: input.name.clone(),
        host: endpoint.host,
        port: endpoint.port,
        use_tls: endpoint.use_tls,
        allow_lan: endpoint.allow_lan,
        lan_warning_acknowledged: endpoint.lan_warning_acknowledged,
        release_profile: profile.as_str().to_owned(),
        connect_timeout_ms: endpoint.connect_timeout_ms,
        request_timeout_ms: endpoint.request_timeout_ms,
        created_at: now.clone(),
        updated_at: now,
    };
    WorkspaceRepository::new(&state.engine.db)
        .save_connection_profile(&rec)
        .map_err(to_ipc_err)?;

    Ok(TallyConnectionDto {
        id: Some(rec.id.to_string()),
        workspace_id: rec.workspace_id.to_string(),
        name: rec.name,
        host: rec.host,
        port: rec.port,
        use_tls: rec.use_tls,
        allow_lan: rec.allow_lan,
        lan_warning_acknowledged: rec.lan_warning_acknowledged,
        release_profile: rec.release_profile,
        connect_timeout_ms: rec.connect_timeout_ms,
        request_timeout_ms: rec.request_timeout_ms,
    })
}

fn conn_record_to_endpoint(c: &TallyConnectionRecord) -> EndpointConfig {
    EndpointConfig {
        host: c.host.clone(),
        port: c.port,
        use_tls: c.use_tls,
        allow_lan: c.allow_lan,
        lan_warning_acknowledged: c.lan_warning_acknowledged,
        release_profile: TallyReleaseProfile::parse(&c.release_profile),
        connect_timeout_ms: c.connect_timeout_ms,
        request_timeout_ms: c.request_timeout_ms,
    }
}

#[tauri::command]
pub async fn tally_connection_test(
    state: State<'_, AppState>,
    connection_id: String,
    _workspace_id: String,
) -> Result<ConnectionTestDto, String> {
    let cid = parse_uuid(&connection_id, ConnectionId::parse)?;
    let rec = WorkspaceRepository::new(&state.engine.db)
        .get_connection(cid)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_CONN_NOT_FOUND] Tally connection not found".to_owned())?;
    let ep = conn_record_to_endpoint(&rec);
    let res = state
        .engine
        .xml_adapter()
        .test_connection(&ep)
        .await
        .map_err(to_ipc_err)?;
    Ok(ConnectionTestDto {
        reachable: res.reachable,
        active_company: res.active_company,
        companies: res.companies,
        supports_native_json: res.capabilities.supports_native_json,
        notes: res.notes,
    })
}

#[tauri::command]
pub async fn tally_connection_fetch_masters(
    state: State<'_, AppState>,
    connection_id: String,
    _workspace_id: String,
    company_id: String,
) -> Result<Vec<MasterDto>, String> {
    let cid = parse_uuid(&connection_id, ConnectionId::parse)?;
    let co_id = parse_uuid(&company_id, CompanyId::parse)?;
    let ws_repo = WorkspaceRepository::new(&state.engine.db);
    let rec = ws_repo
        .get_connection(cid)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_CONN_NOT_FOUND] Connection not found".to_owned())?;
    let company = ws_repo
        .get_company(co_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_COMPANY_NOT_FOUND] Company not found".to_owned())?;
    let ep = conn_record_to_endpoint(&rec);
    let masters = state
        .engine
        .xml_adapter()
        .fetch_masters(&ep, co_id, &company.tally_company_name)
        .await
        .map_err(to_ipc_err)?;
    state
        .engine
        .store_master_list(co_id, &masters)
        .map_err(to_ipc_err)?;
    master_list(state, company_id)
}

#[tauri::command]
pub async fn posting_start(
    state: State<'_, AppState>,
    workspace_id: String,
    batch_id: String,
    connection_id: String,
    chunk_size: usize,
) -> Result<PostingStartDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let bid = parse_uuid(&batch_id, BatchId::parse)?;
    let cid = parse_uuid(&connection_id, ConnectionId::parse)?;

    let bp_repo = BatchPostingRepository::new(&state.engine.db);
    let ws_repo = WorkspaceRepository::new(&state.engine.db);
    let batch = bp_repo
        .get_batch(bid)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_BATCH_NOT_FOUND] Batch not found".to_owned())?;
    let conn = ws_repo
        .get_connection(cid)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_CONN_NOT_FOUND] Connection not found".to_owned())?;
    let company = ws_repo
        .get_company(batch.company_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_COMPANY_NOT_FOUND] Company not found".to_owned())?;

    let masters: Vec<MasterEntity> = state
        .engine
        .load_masters(batch.company_id)
        .map_err(to_ipc_err)?
        .into_iter()
        .filter(|m| m.source == MasterSource::ProposedCreation)
        .collect();
    let v_recs = ImportRepository::new(&state.engine.db)
        .list_vouchers_for_batch(bid)
        .map_err(to_ipc_err)?;
    let vouchers: Vec<CanonicalVoucher> = v_recs
        .into_iter()
        .map(|r| serde_json::from_str(&r.payload_json).map_err(|e| format!("[ERR_VCH_JSON] {e}")))
        .collect::<Result<Vec<_>, _>>()?;

    let ep = conn_record_to_endpoint(&conn);
    let (_cancel_guard, cancel) =
        CancelGuard::register(&state.active_cancellations, batch_id.clone());
    let (plan_id, final_state) = state
        .engine
        .post_approved_batch_xml(
            ws_id,
            bid,
            cid,
            &ep,
            &company.tally_company_name,
            &masters,
            &vouchers,
            chunk_size,
            &cancel,
        )
        .await
        .map_err(to_ipc_err)?;

    let chunks = bp_repo.list_chunks_for_plan(plan_id).map_err(to_ipc_err)?;
    Ok(PostingStartDto {
        plan_id: plan_id.to_string(),
        batch_state: final_state.as_str().to_owned(),
        chunks: chunks
            .into_iter()
            .map(|c| {
                let can_retry = ChunkStatus::parse(&c.status)
                    .map(ChunkStatus::can_safe_retry)
                    .unwrap_or(false);
                PostingChunkDto {
                    id: c.id.to_string(),
                    chunk_index: c.chunk_index,
                    chunk_kind: c.chunk_kind,
                    payload_sha256: c.payload_sha256,
                    status: c.status,
                    attempt_count: c.attempt_count,
                    can_safe_retry: can_retry,
                    updated_at: c.updated_at,
                }
            })
            .collect(),
    })
}

#[tauri::command]
pub fn posting_list_chunks(
    state: State<'_, AppState>,
    batch_id: String,
) -> Result<Vec<PostingChunkDto>, String> {
    let bid = parse_uuid(&batch_id, BatchId::parse)?;
    let bp_repo = BatchPostingRepository::new(&state.engine.db);
    let plans = bp_repo.list_posting_plans(bid).map_err(to_ipc_err)?;
    let mut out = Vec::new();
    for p in plans {
        for c in bp_repo.list_chunks_for_plan(p.id).map_err(to_ipc_err)? {
            let can_retry = ChunkStatus::parse(&c.status)
                .map(ChunkStatus::can_safe_retry)
                .unwrap_or(false);
            out.push(PostingChunkDto {
                id: c.id.to_string(),
                chunk_index: c.chunk_index,
                chunk_kind: c.chunk_kind,
                payload_sha256: c.payload_sha256,
                status: c.status,
                attempt_count: c.attempt_count,
                can_safe_retry: can_retry,
                updated_at: c.updated_at,
            });
        }
    }
    Ok(out)
}

#[tauri::command]
pub async fn posting_retry_chunk(
    state: State<'_, AppState>,
    workspace_id: String,
    batch_id: String,
    chunk_id: String,
    connection_id: String,
) -> Result<PostingChunkDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let bid = parse_uuid(&batch_id, BatchId::parse)?;
    let ch_id = parse_uuid(&chunk_id, PostingChunkId::parse)?;
    let cid = parse_uuid(&connection_id, ConnectionId::parse)?;

    let bp_repo = BatchPostingRepository::new(&state.engine.db);
    let ws_repo = WorkspaceRepository::new(&state.engine.db);
    let plans = bp_repo.list_posting_plans(bid).map_err(to_ipc_err)?;
    let mut target_chunk = None;
    for p in plans {
        if let Ok(c) = state.engine.retry_failed_chunk(ch_id, p.id) {
            target_chunk = Some(c);
            break;
        }
    }
    let chunk = target_chunk.ok_or_else(|| {
        "[ERR_RETRY_BLOCKED] Chunk not found or ineligible for safe retry".to_owned()
    })?;

    let batch = bp_repo
        .get_batch(bid)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_BATCH_NOT_FOUND] Batch not found".to_owned())?;
    let conn = ws_repo
        .get_connection(cid)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_CONN_NOT_FOUND] Connection not found".to_owned())?;
    let company = ws_repo
        .get_company(batch.company_id)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_COMPANY_NOT_FOUND] Company not found".to_owned())?;

    let ep = conn_record_to_endpoint(&conn);
    let item_ids: Vec<String> = serde_json::from_str(&chunk.item_ids_json).unwrap_or_default();
    let payload = tally_adapter::PreparedPayload {
        format: tally_adapter::AdapterFormat::Xml,
        content_type: "text/xml;charset=utf-8".to_owned(),
        body: chunk.payload_text.clone(),
        sha256: chunk.payload_sha256.clone(),
        record_count: item_ids.len(),
    };
    let summary = state
        .engine
        .xml_adapter()
        .submit_payload(&ep, &company.tally_company_name, &payload)
        .await
        .map_err(to_ipc_err)?;
    let (new_status, rec) =
        reconciliation::reconcile_chunk_response(bid, chunk.id, item_ids.len(), &summary);
    bp_repo
        .update_chunk_status(chunk.id, new_status.as_str(), chunk.attempt_count + 1)
        .map_err(to_ipc_err)?;
    bp_repo
        .insert_reconciliation_result(&rec)
        .map_err(to_ipc_err)?;
    ws_repo
        .append_audit_event(
            ws_id,
            "posting_chunk",
            &chunk.id.to_string(),
            "posting.chunk_retried",
            "operator",
            &format!(
                "Retried chunk {} -> {}",
                chunk.chunk_index,
                new_status.as_str()
            ),
            "{}",
        )
        .map_err(to_ipc_err)?;

    Ok(PostingChunkDto {
        id: chunk.id.to_string(),
        chunk_index: chunk.chunk_index,
        chunk_kind: chunk.chunk_kind,
        payload_sha256: chunk.payload_sha256,
        status: new_status.as_str().to_owned(),
        attempt_count: chunk.attempt_count + 1,
        can_safe_retry: new_status.can_safe_retry(),
        updated_at: Utc::now().to_rfc3339(),
    })
}

#[tauri::command]
pub fn reconciliation_list(
    state: State<'_, AppState>,
    batch_id: String,
) -> Result<Vec<ReconciliationDto>, String> {
    let bid = parse_uuid(&batch_id, BatchId::parse)?;
    let recs = BatchPostingRepository::new(&state.engine.db)
        .list_reconciliations(bid)
        .map_err(to_ipc_err)?;
    Ok(recs
        .into_iter()
        .map(|r| ReconciliationDto {
            id: r.id.to_string(),
            batch_id: r.batch_id.to_string(),
            chunk_id: r.chunk_id.map(|c| c.to_string()),
            outcome: r.outcome,
            expected_count: r.expected_count,
            confirmed_count: r.confirmed_count,
            rejected_count: r.rejected_count,
            ignored_or_altered_count: r.ignored_or_altered_count,
            details_json: r.details_json,
            verified_by: r.verified_by,
            verified_at: r.verified_at,
        })
        .collect())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn reconciliation_record_manual(
    state: State<'_, AppState>,
    workspace_id: String,
    batch_id: String,
    chunk_id: Option<String>,
    outcome: String,
    confirmed_count: usize,
    rejected_count: usize,
    note: String,
) -> Result<ReconciliationDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let bid = parse_uuid(&batch_id, BatchId::parse)?;
    let ch_id = chunk_id
        .map(|s| parse_uuid(&s, PostingChunkId::parse))
        .transpose()?;

    let bp_repo = BatchPostingRepository::new(&state.engine.db);
    let batch = bp_repo
        .get_batch(bid)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_BATCH_NOT_FOUND] Batch not found".to_owned())?;

    let parsed_outcome = match outcome.as_str() {
        "ConfirmedImported" => ReconciliationOutcome::ConfirmedImported,
        "ConfirmedRejected" => ReconciliationOutcome::ConfirmedRejected,
        "PartiallyImported" => ReconciliationOutcome::PartiallyImported,
        _ => ReconciliationOutcome::ManualVerificationRequired,
    };

    let rec = build_manual_reconciliation(
        bid,
        ch_id,
        parsed_outcome,
        batch.total_vouchers,
        confirmed_count,
        rejected_count,
        0,
        "operator",
        &note,
    );
    bp_repo
        .insert_reconciliation_result(&rec)
        .map_err(to_ipc_err)?;

    if let Some(cid) = ch_id {
        let new_cs = match parsed_outcome {
            ReconciliationOutcome::ConfirmedImported => ChunkStatus::ConfirmedImported,
            ReconciliationOutcome::ConfirmedRejected => ChunkStatus::ConfirmedRejected,
            ReconciliationOutcome::PartiallyImported => ChunkStatus::PartiallyImported,
            _ => ChunkStatus::ManualVerificationRequired,
        };
        bp_repo
            .update_chunk_status(cid, new_cs.as_str(), 1)
            .map_err(to_ipc_err)?;
    }

    let current_state = BatchState::parse(&batch.state).map_err(to_ipc_err)?;
    if current_state == BatchState::ReconciliationRequired {
        let target = match parsed_outcome {
            ReconciliationOutcome::ConfirmedImported => BatchState::Posted,
            ReconciliationOutcome::PartiallyImported => BatchState::PartiallyPosted,
            ReconciliationOutcome::ConfirmedRejected => BatchState::Failed,
            _ => BatchState::ReconciliationRequired,
        };
        if target != current_state {
            bp_repo
                .update_batch_state(ws_id, bid, target.as_str(), "operator", &note)
                .map_err(to_ipc_err)?;
        }
    }

    Ok(ReconciliationDto {
        id: rec.id.to_string(),
        batch_id: rec.batch_id.to_string(),
        chunk_id: rec.chunk_id.map(|c| c.to_string()),
        outcome: rec.outcome,
        expected_count: rec.expected_count,
        confirmed_count: rec.confirmed_count,
        rejected_count: rec.rejected_count,
        ignored_or_altered_count: rec.ignored_or_altered_count,
        details_json: rec.details_json,
        verified_by: rec.verified_by,
        verified_at: rec.verified_at,
    })
}

#[tauri::command]
pub fn reconciliation_create_reversal(
    state: State<'_, AppState>,
    workspace_id: String,
    batch_id: String,
    reversal_date: String,
) -> Result<BatchDto, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let bid = parse_uuid(&batch_id, BatchId::parse)?;
    let rev_date = NaiveDate::parse_from_str(reversal_date.trim(), "%Y-%m-%d")
        .map_err(|e| format!("[ERR_REV_DATE] Invalid reversal date: {e}"))?;

    let bp_repo = BatchPostingRepository::new(&state.engine.db);
    let orig = bp_repo
        .get_batch(bid)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_BATCH_NOT_FOUND] Batch not found".to_owned())?;
    let v_recs = ImportRepository::new(&state.engine.db)
        .list_vouchers_for_batch(bid)
        .map_err(to_ipc_err)?;
    let posted_vouchers: Vec<CanonicalVoucher> = v_recs
        .into_iter()
        .map(|r| serde_json::from_str(&r.payload_json).map_err(|e| format!("[ERR_VCH_JSON] {e}")))
        .collect::<Result<Vec<_>, _>>()?;

    let rev_vouchers = create_reversal_vouchers(&posted_vouchers, rev_date, "REV");
    let job_id = orig.import_job_id.unwrap_or_else(ImportJobId::new);

    // Persist reversal vouchers so they can be reviewed & approved as a separate batch
    let now = Utc::now().to_rfc3339();
    let rev_recs: Vec<persistence::VoucherRecord> = rev_vouchers
        .iter()
        .map(|v| persistence::VoucherRecord {
            id: v.id,
            batch_id: None,
            import_job_id: job_id,
            company_id: v.company_id,
            voucher_type: v.voucher_type.as_str().to_owned(),
            voucher_number: v.voucher_number.clone(),
            reference: v.reference.clone(),
            voucher_date: v.voucher_date.format("%Y-%m-%d").to_string(),
            party_ledger_name: v.party_ledger.as_ref().map(|p| p.ledger_name.clone()),
            narration: v.narration.clone(),
            currency: v.currency.as_str().to_owned(),
            currency_scale: v.currency.scale(),
            grouping_key: v.grouping_key.clone(),
            grouping_explanation: v.grouping_explanation.clone(),
            validation_state: format!("{:?}", v.validation_state),
            posting_state: format!("{:?}", v.posting_state),
            payload_json: serde_json::to_string(v).unwrap_or_else(|_| "{}".to_owned()),
            created_at: now.clone(),
            updated_at: now.clone(),
        })
        .collect();
    ImportRepository::new(&state.engine.db)
        .upsert_vouchers(&rev_recs, &[])
        .map_err(to_ipc_err)?;

    let report = ValidationReport::from_issues(Vec::new());
    let rev_batch = state
        .engine
        .create_and_prepare_batch(
            ws_id,
            orig.company_id,
            Some(job_id),
            &format!("Reversal of {}", orig.name),
            &GroupingStrategy::default(),
            &rev_vouchers,
            &report,
        )
        .map_err(to_ipc_err)?;

    WorkspaceRepository::new(&state.engine.db)
        .append_audit_event(
            ws_id,
            "batch",
            &rev_batch.id.to_string(),
            "batch.reversal_drafted",
            "operator",
            &format!("Created explicit reversal batch for '{}'", orig.name),
            "{}",
        )
        .map_err(to_ipc_err)?;

    Ok(BatchDto {
        id: rev_batch.id.to_string(),
        workspace_id: rev_batch.workspace_id.to_string(),
        company_id: rev_batch.company_id.to_string(),
        import_job_id: rev_batch.import_job_id.map(|j| j.to_string()),
        name: rev_batch.name,
        state: rev_batch.state,
        total_vouchers: rev_batch.total_vouchers,
        total_debit: rev_batch.total_debit,
        total_credit: rev_batch.total_credit,
        currency: rev_batch.currency,
        created_at: rev_batch.created_at,
        updated_at: rev_batch.updated_at,
    })
}

#[tauri::command]
pub fn audit_list(
    state: State<'_, AppState>,
    workspace_id: String,
    limit: usize,
) -> Result<Vec<AuditEventDto>, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    let events = WorkspaceRepository::new(&state.engine.db)
        .list_audit_events(ws_id, limit.min(500))
        .map_err(to_ipc_err)?;
    Ok(events
        .into_iter()
        .map(|e| AuditEventDto {
            id: e.id.to_string(),
            entity_type: e.entity_type,
            entity_id: e.entity_id,
            action: e.action,
            actor: e.actor,
            summary: e.summary,
            created_at: e.created_at,
        })
        .collect())
}

#[tauri::command]
pub fn backup_create(
    state: State<'_, AppState>,
    dest_path: String,
) -> Result<BackupManifestDto, String> {
    let m = BackupService::create_backup(&state.engine.db, &dest_path).map_err(to_ipc_err)?;
    Ok(BackupManifestDto {
        backup_path: m.backup_path.to_string_lossy().into_owned(),
        manifest_path: m.manifest_path.to_string_lossy().into_owned(),
        sha256: m.sha256,
        byte_size: m.byte_size,
        created_at: m.created_at,
        schema_version: m.schema_version,
    })
}

#[tauri::command]
pub fn backup_verify(backup_path: String) -> Result<bool, String> {
    BackupService::verify_sqlite_integrity(&backup_path).map_err(to_ipc_err)?;
    Ok(true)
}

#[tauri::command]
pub fn workspace_company_summaries(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<CompanySummaryRecord>, String> {
    let ws_id = parse_uuid(&workspace_id, WorkspaceId::parse)?;
    WorkspaceRepository::new(&state.engine.db)
        .list_company_summaries(ws_id)
        .map_err(to_ipc_err)
}

#[tauri::command]
pub fn reconciliation_two_way_diff_xml(
    state: State<'_, AppState>,
    batch_id: String,
    tally_daybook_xml_path: String,
) -> Result<TwoWayDiffReport, String> {
    let bid = parse_uuid(&batch_id, BatchId::parse)?;
    let xml_path =
        file_export::validate_export_path(tally_daybook_xml_path.trim()).map_err(to_ipc_err)?;
    let raw_bytes = std::fs::read(&xml_path)
        .map_err(|e| format!("[ERR_DAYBOOK_READ] Failed reading DayBook XML: {e}"))?;
    let daybook = parse_daybook_vouchers_xml(&raw_bytes).map_err(to_ipc_err)?;
    let remotes: Vec<RemoteVoucherSnapshot> = daybook
        .into_iter()
        .map(|d| RemoteVoucherSnapshot {
            voucher_type: d.voucher_type,
            voucher_number: d.voucher_number,
            voucher_date: d.voucher_date,
            party_ledger_name: d.party_ledger_name,
            guid: d.guid,
            total_debit: d.total_debit,
            total_credit: d.total_credit,
        })
        .collect();

    let v_recs = ImportRepository::new(&state.engine.db)
        .list_vouchers_for_batch(bid)
        .map_err(to_ipc_err)?;
    let locals: Vec<CanonicalVoucher> = v_recs
        .into_iter()
        .map(|r| serde_json::from_str(&r.payload_json).map_err(|e| format!("[ERR_VCH_JSON] {e}")))
        .collect::<Result<Vec<_>, _>>()?;

    Ok(compute_two_way_diff(&locals, &remotes))
}

#[tauri::command]
pub fn reconciliation_cross_batch_duplicates(
    state: State<'_, AppState>,
    batch_id: String,
) -> Result<DuplicateForensicReport, String> {
    let bid = parse_uuid(&batch_id, BatchId::parse)?;
    let bp_repo = BatchPostingRepository::new(&state.engine.db);
    let batch = bp_repo
        .get_batch(bid)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_BATCH_NOT_FOUND] Batch not found".to_owned())?;

    let imp_repo = ImportRepository::new(&state.engine.db);
    let cand_recs = imp_repo.list_vouchers_for_batch(bid).map_err(to_ipc_err)?;
    let candidates: Vec<CanonicalVoucher> = cand_recs
        .into_iter()
        .map(|r| serde_json::from_str(&r.payload_json).map_err(|e| format!("[ERR_VCH_JSON] {e}")))
        .collect::<Result<Vec<_>, _>>()?;

    let hist_recs = imp_repo
        .list_company_vouchers_for_forensics(batch.company_id, Some(bid))
        .map_err(to_ipc_err)?;
    let mut historical = Vec::with_capacity(hist_recs.len());
    for (vr, batch_name) in hist_recs {
        let Ok(vdate) = NaiveDate::parse_from_str(vr.voucher_date.trim(), "%Y-%m-%d") else {
            continue;
        };
        let amount = serde_json::from_str::<CanonicalVoucher>(&vr.payload_json)
            .ok()
            .and_then(|v| {
                let dr = v.total_debits().ok()?.amount();
                let cr = v.total_credits().ok()?.amount();
                Some(dr.max(cr))
            })
            .unwrap_or(Decimal::ZERO);
        historical.push(HistoricalVoucherRef {
            voucher_id: vr.id,
            batch_id: vr.batch_id,
            batch_name,
            voucher_type: vr.voucher_type,
            voucher_number: vr.voucher_number,
            voucher_date: vdate,
            party_ledger_name: vr.party_ledger_name,
            amount,
        });
    }

    Ok(analyze_cross_batch_duplicates(&candidates, &historical))
}

#[tauri::command]
pub fn gst_generate_gstr1_report(
    state: State<'_, AppState>,
    batch_id: String,
) -> Result<Gstr1Report, String> {
    let bid = parse_uuid(&batch_id, BatchId::parse)?;
    let v_recs = ImportRepository::new(&state.engine.db)
        .list_vouchers_for_batch(bid)
        .map_err(to_ipc_err)?;
    let vouchers: Vec<CanonicalVoucher> = v_recs
        .into_iter()
        .map(|r| serde_json::from_str(&r.payload_json).map_err(|e| format!("[ERR_VCH_JSON] {e}")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(build_gstr1_report(&vouchers))
}

#[tauri::command]
pub fn gst_reconcile_gstr2b_csv(
    state: State<'_, AppState>,
    batch_id: String,
    gstr2b_csv_path: String,
) -> Result<Gstr2bReconciliationReport, String> {
    let bid = parse_uuid(&batch_id, BatchId::parse)?;
    let csv_path = file_export::validate_export_path(gstr2b_csv_path.trim()).map_err(to_ipc_err)?;
    let csv_bytes = std::fs::read(&csv_path)
        .map_err(|e| format!("[ERR_GSTR2B_READ] Failed reading GSTR-2B CSV: {e}"))?;
    let v_recs = ImportRepository::new(&state.engine.db)
        .list_vouchers_for_batch(bid)
        .map_err(to_ipc_err)?;
    let vouchers: Vec<CanonicalVoucher> = v_recs
        .into_iter()
        .map(|r| serde_json::from_str(&r.payload_json).map_err(|e| format!("[ERR_VCH_JSON] {e}")))
        .collect::<Result<Vec<_>, _>>()?;
    reconcile_gstr2b_csv(&vouchers, &csv_bytes).map_err(to_ipc_err)
}

#[tauri::command]
pub fn batch_export_audit_pack(
    state: State<'_, AppState>,
    batch_id: String,
    dest_zip_path: String,
) -> Result<AuditPackExportResult, String> {
    let bid = parse_uuid(&batch_id, BatchId::parse)?;
    let bp_repo = BatchPostingRepository::new(&state.engine.db);
    let batch = bp_repo
        .get_batch(bid)
        .map_err(to_ipc_err)?
        .ok_or_else(|| "[ERR_BATCH_NOT_FOUND] Batch not found".to_owned())?;
    let ws_repo = WorkspaceRepository::new(&state.engine.db);
    let company_name = ws_repo
        .get_company(batch.company_id)
        .map_err(to_ipc_err)?
        .map(|c| c.tally_company_name)
        .unwrap_or_else(|| "Default Company".to_owned());

    let imp_repo = ImportRepository::new(&state.engine.db);
    let v_recs = imp_repo.list_vouchers_for_batch(bid).map_err(to_ipc_err)?;
    let vouchers: Vec<CanonicalVoucher> = v_recs
        .into_iter()
        .map(|r| serde_json::from_str(&r.payload_json).map_err(|e| format!("[ERR_VCH_JSON] {e}")))
        .collect::<Result<Vec<_>, _>>()?;
    let master_recs = imp_repo
        .list_masters(batch.company_id)
        .map_err(to_ipc_err)?;
    let masters: Vec<MasterEntity> = master_recs
        .into_iter()
        .map(|m| MasterEntity {
            id: m.id,
            company_id: m.company_id,
            kind: MasterKind::parse(&m.kind).unwrap_or(MasterKind::Ledger),
            name: m.name,
            parent_name: m.parent_name,
            source: MasterSource::UserList,
        })
        .collect();

    let reconciliations = bp_repo.list_reconciliations(bid).map_err(to_ipc_err)?;
    let audit_events = ws_repo
        .list_audit_events(batch.workspace_id, 500)
        .map_err(to_ipc_err)?;
    let reconciliations_json = serde_json::to_string_pretty(&reconciliations)
        .map_err(|e| format!("[ERR_REC_JSON] {e}"))?;
    let audit_events_json =
        serde_json::to_string_pretty(&audit_events).map_err(|e| format!("[ERR_AUDIT_JSON] {e}"))?;

    let res = export_ca_audit_pack(
        dest_zip_path.trim(),
        &company_name,
        &batch.id.to_string(),
        &batch.name,
        &masters,
        &vouchers,
        &reconciliations_json,
        &audit_events_json,
        TallyReleaseProfile::TallyPrime1To6,
    )
    .map_err(to_ipc_err)?;

    bp_repo
        .insert_export_artifact(&persistence::ExportArtifactRecord {
            id: common::ExportArtifactId::new(),
            batch_id: bid,
            format: "AuditPackZip".to_owned(),
            scope: "FullBatch".to_owned(),
            file_path: res.zip_path.clone(),
            sha256: res.zip_sha256.clone(),
            record_count: vouchers.len(),
            created_at: Utc::now().to_rfc3339(),
        })
        .map_err(to_ipc_err)?;
    ws_repo
        .append_audit_event(
            batch.workspace_id,
            "batch",
            &batch.id.to_string(),
            "batch.audit_pack_exported",
            "operator",
            &format!(
                "Exported CA Audit Pack '{}' (sha256={})",
                res.zip_path, res.zip_sha256
            ),
            "{}",
        )
        .map_err(to_ipc_err)?;

    Ok(res)
}

#[tauri::command]
pub fn backup_create_encrypted(
    state: State<'_, AppState>,
    dest_path: String,
    passphrase: String,
) -> Result<EncryptedBackupManifest, String> {
    BackupService::create_encrypted_backup(&state.engine.db, &dest_path, &passphrase)
        .map_err(to_ipc_err)
}

#[tauri::command]
pub fn backup_verify_encrypted(enc_path: String, passphrase: String) -> Result<bool, String> {
    BackupService::verify_encrypted_backup(&enc_path, &passphrase).map_err(to_ipc_err)
}
