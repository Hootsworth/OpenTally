//! Persistence record models matching SQLite tables.

use common::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceRecord {
    pub id: WorkspaceId,
    pub name: String,
    pub description: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanyProfileRecord {
    pub id: CompanyId,
    pub workspace_id: WorkspaceId,
    pub display_name: String,
    pub tally_company_name: String,
    pub default_currency: String,
    pub currency_scale: u32,
    pub fiscal_year_start: Option<String>,
    pub fiscal_year_end: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TallyConnectionRecord {
    pub id: ConnectionId,
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub use_tls: bool,
    pub allow_lan: bool,
    pub lan_warning_acknowledged: bool,
    pub release_profile: String,
    pub connect_timeout_ms: u64,
    pub request_timeout_ms: u64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceFileRecord {
    pub id: SourceFileId,
    pub workspace_id: WorkspaceId,
    pub file_name: String,
    pub canonical_path: String,
    pub format: String,
    pub sha256: String,
    pub byte_size: u64,
    pub imported_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceWorksheetRecord {
    pub id: WorksheetId,
    pub source_file_id: SourceFileId,
    pub sheet_name: String,
    pub sheet_index: usize,
    pub total_rows: usize,
    pub total_cols: usize,
    pub detected_header_row: Option<usize>,
    pub headerless: bool,
    pub headers_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceRowRecord {
    pub id: SourceRowId,
    pub worksheet_id: WorksheetId,
    pub row_number: usize,
    pub status: String,
    pub cells_json: String,
    pub diagnostics_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MappingTemplateRecord {
    pub id: MappingTemplateId,
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub description: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MappingTemplateVersionRecord {
    pub id: MappingVersionId,
    pub template_id: MappingTemplateId,
    pub version_number: u32,
    pub spec_json: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportJobRecord {
    pub id: ImportJobId,
    pub workspace_id: WorkspaceId,
    pub company_id: CompanyId,
    pub source_file_id: SourceFileId,
    pub worksheet_id: WorksheetId,
    pub mapping_version_id: Option<MappingVersionId>,
    pub stage: String,
    pub status: String,
    pub checkpoint_row: usize,
    pub total_rows: usize,
    pub skipped_rows: usize,
    pub error_message: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchRecord {
    pub id: BatchId,
    pub workspace_id: WorkspaceId,
    pub company_id: CompanyId,
    pub import_job_id: Option<ImportJobId>,
    pub name: String,
    pub state: String,
    pub grouping_strategy_json: String,
    pub total_vouchers: usize,
    pub total_debit: String,
    pub total_credit: String,
    pub currency: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoucherRecord {
    pub id: VoucherId,
    pub batch_id: Option<BatchId>,
    pub import_job_id: ImportJobId,
    pub company_id: CompanyId,
    pub voucher_type: String,
    pub voucher_number: String,
    pub reference: String,
    pub voucher_date: String,
    pub party_ledger_name: Option<String>,
    pub narration: String,
    pub currency: String,
    pub currency_scale: u32,
    pub grouping_key: String,
    pub grouping_explanation: String,
    pub validation_state: String,
    pub posting_state: String,
    pub payload_json: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasterRecord {
    pub id: MasterId,
    pub company_id: CompanyId,
    pub kind: String,
    pub name: String,
    pub parent_name: Option<String>,
    pub source: String,
    pub status: String,
    pub metadata_json: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationIssueRecord {
    pub id: ValidationIssueId,
    pub import_job_id: ImportJobId,
    pub voucher_id: Option<VoucherId>,
    pub source_row_id: Option<SourceRowId>,
    pub cell_ref: Option<String>,
    pub field_path: String,
    pub code: String,
    pub severity: String,
    pub message: String,
    pub rule_id: String,
    pub rule_version: String,
    pub suggested_action: Option<String>,
    pub resolution_status: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostingPlanRecord {
    pub id: PostingPlanId,
    pub batch_id: BatchId,
    pub connection_id: ConnectionId,
    pub adapter_kind: String,
    pub chunk_size: usize,
    pub expected_voucher_count: usize,
    pub expected_debit_total: String,
    pub expected_credit_total: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostingChunkRecord {
    pub id: PostingChunkId,
    pub posting_plan_id: PostingPlanId,
    pub chunk_index: usize,
    pub chunk_kind: String,
    pub item_ids_json: String,
    pub payload_sha256: String,
    pub payload_text: String,
    pub status: String,
    pub attempt_count: usize,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostingAttemptRecord {
    pub id: PostingAttemptId,
    pub chunk_id: PostingChunkId,
    pub attempt_number: usize,
    pub http_status: Option<u16>,
    pub transport_outcome: String,
    pub parsed_created: usize,
    pub parsed_altered: usize,
    pub parsed_ignored: usize,
    pub parsed_errors: usize,
    pub line_errors_json: String,
    pub response_sha256: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconciliationRecord {
    pub id: ReconciliationId,
    pub batch_id: BatchId,
    pub chunk_id: Option<PostingChunkId>,
    pub outcome: String,
    pub expected_count: usize,
    pub confirmed_count: usize,
    pub rejected_count: usize,
    pub ignored_or_altered_count: usize,
    pub details_json: String,
    pub verified_by: String,
    pub verified_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportArtifactRecord {
    pub id: ExportArtifactId,
    pub batch_id: BatchId,
    pub format: String,
    pub scope: String,
    pub file_path: String,
    pub sha256: String,
    pub record_count: usize,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEventRecord {
    pub id: AuditEventId,
    pub workspace_id: WorkspaceId,
    pub entity_type: String,
    pub entity_id: String,
    pub action: String,
    pub actor: String,
    pub summary: String,
    pub metadata_json: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanySummaryRecord {
    pub company_id: CompanyId,
    pub display_name: String,
    pub tally_company_name: String,
    pub default_currency: String,
    pub fiscal_year_start: Option<String>,
    pub fiscal_year_end: Option<String>,
    pub batch_count: usize,
    pub voucher_count: usize,
    pub master_count: usize,
    pub last_batch_at: Option<String>,
}
