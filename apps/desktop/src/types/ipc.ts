export interface WorkspaceDto {
  id: string;
  name: string;
  description: string;
  created_at: string;
  updated_at: string;
}

export interface CompanyProfileDto {
  id: string;
  workspace_id: string;
  display_name: string;
  tally_company_name: string;
  default_currency: string;
  currency_scale: number;
  fiscal_year_start: string | null;
  fiscal_year_end: string | null;
}

export interface TallyConnectionDto {
  id: string;
  workspace_id: string;
  name: string;
  host: string;
  port: number;
  use_tls: boolean;
  allow_lan: boolean;
  lan_warning_acknowledged: boolean;
  release_profile: "TallyErp9_6x" | "TallyPrime_1_to_6" | "TallyPrime_7_Plus";
  connect_timeout_ms: number;
  request_timeout_ms: number;
}

export interface WorksheetSummaryDto {
  id: string;
  sheet_name: string;
  sheet_index: number;
  total_rows: number;
  total_cols: number;
  detected_header_row: number | null;
  headerless: boolean;
  preview_headers: string[];
  merged_regions: string[];
}

export interface SourceFileInspectionDto {
  source_file_id: string;
  file_name: string;
  canonical_path: string;
  format: string;
  sha256: string;
  byte_size: number;
  worksheets: WorksheetSummaryDto[];
}

export interface SourceRowDto {
  id: string;
  row_number: number;
  status: string;
  cells: string[];
  diagnostics: Array<{ a1_ref: string; code: string; message: string }>;
}

export interface IngestionResultDto {
  import_job_id: string;
  total_rows: number;
  data_rows: number;
  blank_rows: number;
  malformed_rows: number;
  formula_cells: number;
  formula_no_cache_cells: number;
  diagnostics: Array<{ a1_ref: string; code: string; message: string }>;
}

export interface FieldMappingInputDto {
  target: string;
  col_index: number;
  col_name: string;
  constant_value?: string | null;
  default_value?: string | null;
  required: boolean;
}

export interface MappingTemplateDto {
  template_id: string;
  version_id: string;
  name: string;
  version_number: number;
  spec_json: string;
}

export interface BillAllocationDto {
  bill_type: string;
  bill_name: string;
  amount: string;
  credit_period: string | null;
}

export interface CostCentreAllocationDto {
  category_name: string;
  cost_centre_name: string;
  amount: string;
}

export interface InventoryLineDto {
  stock_item_name: string;
  godown_name: string | null;
  unit_name: string;
  quantity: string;
  rate: string;
  amount: string;
  discount_percent: string | null;
  batch_name: string | null;
  mfg_date: string | null;
  expiry_date: string | null;
  ledger_name: string | null;
}

export interface VoucherEntryDto {
  id: string;
  ledger_name: string;
  direction: "Debit" | "Credit";
  amount: string; // canonical decimal string
  currency: string;
  is_party_line: boolean;
  match_status: string;
  bill_allocations?: BillAllocationDto[];
  cost_centre_allocations?: CostCentreAllocationDto[];
}

export interface TaxDetailDto {
  tax_regime: string;
  supply_type: string;
  taxable_amount: string;
  cgst_amount: string;
  sgst_amount: string;
  igst_amount: string;
  cess_amount: string;
  hsn_sac: string | null;
  party_gstin: string | null;
  place_of_supply: string | null;
  reverse_charge: boolean;
  original_invoice_number: string | null;
  original_invoice_date: string | null;
}

export interface VoucherDto {
  id: string;
  voucher_type: string;
  voucher_number: string;
  reference: string;
  voucher_date: string;
  party_ledger: string | null;
  narration: string;
  currency: string;
  total_debit: string;
  total_credit: string;
  balanced: boolean;
  grouping_key: string;
  grouping_explanation: string;
  validation_state: string;
  posting_state: string;
  row_numbers: number[];
  cell_refs: string[];
  entries: VoucherEntryDto[];
  tax_details?: TaxDetailDto[];
  inventory_lines?: InventoryLineDto[];
}

export interface NarrationRuleDto {
  id: string;
  name: string;
  priority: number;
  match_kind: "Contains" | "StartsWith" | "Regex";
  pattern: string;
  direction_filter: string | null;
  target_voucher_type: string;
  target_ledger: string;
  enabled: boolean;
}

export interface PresetColumnHintDto {
  target: string;
  header_aliases: string[];
  required: boolean;
}

export interface MappingPresetDto {
  id: string;
  name: string;
  category: "BankStatement" | "Marketplace" | "Billing";
  description: string;
  date_locale: string;
  number_locale: string;
  default_voucher_type: string | null;
  grouping_strategy: string;
  column_hints: PresetColumnHintDto[];
  narration_rules: NarrationRuleDto[];
}

export interface PresetMatchDto {
  preset: MappingPresetDto;
  matched_columns: Array<[number, string]>;
  score_percent: number;
}

export interface ImportedPortableTemplateDto {
  template: MappingTemplateDto;
  category: string;
  narration_rules: NarrationRuleDto[];
}

export interface RunningBalanceDiscrepancyDto {
  row_number: number;
  expected: string;
  actual: string;
  discrepancy: string;
}

export interface ProgressEventDto {
  operation_id?: string;
  job_id: string;
  stage: string;
  processed: number;
  total: number;
  message: string;
}

export interface VoucherEntryEditDto {
  id?: string | null;
  ledger_name: string;
  direction: "Debit" | "Credit";
  amount: string;
  is_party_line: boolean;
}

export interface VoucherInlineEditInputDto {
  voucher_id: string;
  voucher_type: string;
  voucher_date: string;
  voucher_number: string;
  reference: string;
  party_ledger: string | null;
  narration: string;
  entries: VoucherEntryEditDto[];
}

export type BulkEditOperationDto =
  | { kind: "ReplaceLedger"; from: string; to: string }
  | { kind: "SetVoucherType"; voucher_type: string }
  | { kind: "FindReplaceNarration"; find: string; replace: string }
  | { kind: "ApplyRoundOff"; ledger_name: string; max_tolerance: string };

export interface VoucherMutationResultDto {
  vouchers: VoucherDto[];
  issues: ValidationIssueDto[];
  modified_count: number;
  can_undo: boolean;
  can_redo: boolean;
}

export interface TranslatedTallyErrorDto {
  raw: string;
  category: string;
  summary: string;
  suggested_fix: string;
}

export interface ValidationIssueDto {
  id: string;
  voucher_id: string | null;
  source_row_id: string | null;
  cell_ref: string | null;
  field_path: string;
  code: string;
  severity: "Error" | "Warning" | "Info";
  message: string;
  rule_id: string;
  rule_version: string;
  suggested_action: string | null;
  resolution_status: "Open" | "Resolved" | "AcknowledgedWarning";
}

export interface MasterDto {
  id: string;
  company_id: string;
  kind: string;
  name: string;
  parent_name: string | null;
  source: string;
}

export interface MasterMatchSuggestionDto {
  source_ledger_name: string;
  outcome: "Exact" | "FuzzyCandidates" | "Ambiguous" | "Missing";
  candidates: Array<{ master_id: string; master_name: string; parent_name: string | null; score_bps: number }>;
}

export interface BatchDto {
  id: string;
  workspace_id: string;
  company_id: string;
  import_job_id: string | null;
  name: string;
  state: string;
  total_vouchers: number;
  total_debit: string;
  total_credit: string;
  currency: string;
  created_at: string;
  updated_at: string;
}

export interface PostingChunkDto {
  id: string;
  chunk_index: number;
  chunk_kind: string;
  payload_sha256: string;
  status: string;
  attempt_count: number;
  can_safe_retry: boolean;
  updated_at: string;
}

export interface ReconciliationDto {
  id: string;
  batch_id: string;
  chunk_id: string | null;
  outcome: string;
  expected_count: number;
  confirmed_count: number;
  rejected_count: number;
  ignored_or_altered_count: number;
  details_json: string;
  verified_by: string;
  verified_at: string;
}

export interface ExportResultDto {
  file_path: string;
  sha256: string;
  byte_size: number;
  record_count: number;
  format: string;
  preview_excerpt: string;
}

export interface ConnectionTestDto {
  reachable: boolean;
  active_company: string | null;
  companies: string[];
  supports_native_json: boolean;
  notes: string;
}

export interface AuditEventDto {
  id: string;
  entity_type: string;
  entity_id: string;
  action: string;
  actor: string;
  summary: string;
  created_at: string;
}

export interface BackupManifestDto {
  backup_path: string;
  manifest_path: string;
  sha256: string;
  byte_size: number;
  created_at: string;
  schema_version: number;
}
