import { invoke } from "@tauri-apps/api/core";
import type {
  AuditEventDto,
  AuditPackExportResultDto,
  BackupManifestDto,
  BatchDto,
  BulkEditOperationDto,
  CompanyProfileDto,
  CompanySummaryDto,
  ConnectionTestDto,
  DuplicateForensicReportDto,
  EncryptedBackupManifestDto,
  ExportResultDto,
  FieldMappingInputDto,
  Gstr1ReportDto,
  Gstr2bReconciliationReportDto,
  ImportedPortableTemplateDto,
  IngestionResultDto,
  MappingTemplateDto,
  MasterDto,
  MasterMatchSuggestionDto,
  NarrationRuleDto,
  PostingChunkDto,
  PresetMatchDto,
  ReconciliationDto,
  RunningBalanceDiscrepancyDto,
  SourceFileInspectionDto,
  SourceRowDto,
  TallyConnectionDto,
  TranslatedTallyErrorDto,
  TwoWayDiffReportDto,
  ValidationIssueDto,
  VoucherDto,
  VoucherInlineEditInputDto,
  VoucherMutationResultDto,
  WorkspaceDto,
} from "../types/ipc";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

async function callBackend<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    throw new Error(
      `Desktop backend unavailable (browser preview mode). Launch openTally via Tauri to execute '${cmd}'.`
    );
  }
  return invoke<T>(cmd, args);
}

export const api = {
  // Workspace & Company
  workspaceList: () => callBackend<WorkspaceDto[]>("workspace_list"),
  workspaceCreate: (name: string, description: string) =>
    callBackend<WorkspaceDto>("workspace_create", { name, description }),
  companyList: (workspaceId: string) =>
    callBackend<CompanyProfileDto[]>("workspace_list_companies", { workspaceId }),
  companyCreate: (input: {
    workspaceId: string;
    displayName: string;
    tallyCompanyName: string;
    defaultCurrency: string;
    currencyScale: number;
    fiscalYearStart: string | null;
    fiscalYearEnd: string | null;
  }) => callBackend<CompanyProfileDto>("workspace_create_company", input),

  // Source File & Ingestion
  sourceFileInspect: (workspaceId: string, filePath: string) =>
    callBackend<SourceFileInspectionDto>("source_file_inspect", { workspaceId, filePath }),
  importIngestWorksheet: (input: {
    workspaceId: string;
    companyId: string;
    sourceFileId: string;
    worksheetId: string;
    headerRow1based: number | null;
  }) => callBackend<IngestionResultDto>("import_ingest_worksheet", input),
  sourceRowsList: (worksheetId: string, offset: number, limit: number) =>
    callBackend<SourceRowDto[]>("source_file_list_rows", { worksheetId, offset, limit }),

  // Mapping
  mappingSaveTemplate: (input: {
    workspaceId: string;
    name: string;
    description: string;
    worksheetName: string;
    headerRow1based: number | null;
    headerless: boolean;
    dateLocale: string;
    numberLocale: string;
    defaultCurrency: string;
    defaultVoucherType: string | null;
    groupingStrategy: string;
    fieldMappings: FieldMappingInputDto[];
  }) => callBackend<MappingTemplateDto>("mapping_save_template", input),
  mappingListTemplates: (workspaceId: string) =>
    callBackend<MappingTemplateDto[]>("mapping_list_templates", { workspaceId }),
  presetsList: (headers: string[] | null) =>
    callBackend<PresetMatchDto[]>("presets_list", { headers }),
  templateExportPortable: (input: {
    name: string;
    description: string;
    category: string;
    specJson: string;
    narrationRules: NarrationRuleDto[];
    destPath: string;
  }) => callBackend<string>("template_export_portable", input),
  templateImportPortable: (workspaceId: string, filePath: string) =>
    callBackend<ImportedPortableTemplateDto>("template_import_portable", { workspaceId, filePath }),
  bankApplyNarrationRules: (
    workspaceId: string,
    importJobId: string,
    bankLedgerName: string,
    rules: NarrationRuleDto[]
  ) =>
    callBackend<VoucherMutationResultDto>("bank_apply_narration_rules", {
      workspaceId,
      importJobId,
      bankLedgerName,
      rules,
    }),
  bankVerifyRunningBalance: (input: {
    worksheetId: string;
    debitCol: number | null;
    creditCol: number | null;
    balanceCol: number;
    numberLocale: string;
  }) => callBackend<RunningBalanceDiscrepancyDto[]>("bank_verify_running_balance", input),

  // Pipeline: Normalize -> Group -> Validate
  importRunPipeline: (input: {
    importJobId: string;
    mappingVersionId: string;
    groupingStrategy: string;
    sequentialAnchorFields?: string[];
  }) =>
    callBackend<{
      vouchers: VoucherDto[];
      issues: ValidationIssueDto[];
      error_count: number;
      warning_count: number;
    }>("import_run_pipeline", input),

  // Vouchers & Grouping
  voucherListForJob: (importJobId: string) =>
    callBackend<VoucherDto[]>("voucher_list_for_job", { importJobId }),
  voucherUpdateInline: (
    workspaceId: string,
    importJobId: string,
    input: VoucherInlineEditInputDto
  ) =>
    callBackend<VoucherMutationResultDto>("voucher_update_inline", {
      workspaceId,
      importJobId,
      input,
    }),
  voucherBulkEdit: (
    workspaceId: string,
    importJobId: string,
    voucherIds: string[],
    operation: BulkEditOperationDto
  ) =>
    callBackend<VoucherMutationResultDto>("voucher_bulk_edit", {
      workspaceId,
      importJobId,
      voucherIds,
      operation,
    }),
  voucherUndo: (workspaceId: string, importJobId: string) =>
    callBackend<VoucherMutationResultDto>("voucher_undo", { workspaceId, importJobId }),
  voucherRedo: (workspaceId: string, importJobId: string) =>
    callBackend<VoucherMutationResultDto>("voucher_redo", { workspaceId, importJobId }),
  operationCancel: (operationId: string) =>
    callBackend<boolean>("operation_cancel", { operationId }),
  tallyTranslateLineErrors: (lineErrors: string[]) =>
    callBackend<TranslatedTallyErrorDto[]>("tally_translate_line_errors", { lineErrors }),
  groupingSplitVoucher: (importJobId: string, voucherId: string, splitRowIds: string[]) =>
    callBackend<VoucherDto[]>("grouping_split_voucher", { importJobId, voucherId, splitRowIds }),
  groupingMergeVouchers: (importJobId: string, targetVoucherId: string, sourceVoucherIds: string[]) =>
    callBackend<VoucherDto[]>("grouping_merge_vouchers", {
      importJobId,
      targetVoucherId,
      sourceVoucherIds,
    }),

  // Validation
  validationListIssues: (importJobId: string) =>
    callBackend<ValidationIssueDto[]>("validation_list_issues", { importJobId }),
  validationResolveIssue: (input: {
    workspaceId: string;
    importJobId: string;
    issueId: string;
    newStatus: "Resolved" | "AcknowledgedWarning";
    note: string;
  }) => callBackend<void>("validation_resolve_issue", input),
  validationBulkAcknowledgeWarnings: (input: {
    workspaceId: string;
    importJobId: string;
    codeFilter: string | null;
    note: string;
  }) => callBackend<number>("validation_bulk_acknowledge_warnings", input),

  // Masters
  masterList: (companyId: string) =>
    callBackend<MasterDto[]>("master_list", { companyId }),
  masterImportCsv: (companyId: string, csvPath: string) =>
    callBackend<MasterDto[]>("master_import_csv", { companyId, csvPath }),
  masterAnalyzeJobLedgers: (companyId: string, importJobId: string) =>
    callBackend<MasterMatchSuggestionDto[]>("master_analyze_job_ledgers", {
      companyId,
      importJobId,
    }),
  masterApproveMapping: (input: {
    workspaceId: string;
    companyId: string;
    importJobId: string;
    sourceLedgerName: string;
    targetLedgerName: string;
    masterId: string | null;
    proposeParentGroup: string | null;
  }) => callBackend<VoucherDto[]>("master_approve_mapping", input),

  // Batch, Export, Posting & Reconciliation
  batchCreate: (input: {
    workspaceId: string;
    companyId: string;
    importJobId: string;
    name: string;
  }) => callBackend<BatchDto>("batch_create", input),
  batchList: (workspaceId: string) =>
    callBackend<BatchDto[]>("batch_list", { workspaceId }),
  batchApprove: (input: {
    workspaceId: string;
    batchId: string;
    warningsAcknowledged: boolean;
    approvedBy: string;
    notes: string;
  }) => callBackend<BatchDto>("batch_approve", input),
  batchExport: (input: {
    workspaceId: string;
    batchId: string;
    destPath: string;
    format: "TallyXml" | "TallyJson" | "AuditCsv";
    scope: "FullBatch" | "VouchersOnly" | "MastersOnly";
  }) => callBackend<ExportResultDto>("batch_export", input),

  // Tally Connection & Posting
  connectionList: (workspaceId: string) =>
    callBackend<TallyConnectionDto[]>("tally_connection_list", { workspaceId }),
  connectionSave: (input: Omit<TallyConnectionDto, "id"> & { id?: string }) =>
    callBackend<TallyConnectionDto>("tally_connection_save", { input }),
  connectionTest: (connectionId: string, workspaceId: string) =>
    callBackend<ConnectionTestDto>("tally_connection_test", { connectionId, workspaceId }),
  connectionFetchMasters: (connectionId: string, workspaceId: string, companyId: string) =>
    callBackend<MasterDto[]>("tally_connection_fetch_masters", {
      connectionId,
      workspaceId,
      companyId,
    }),

  postingStart: (input: {
    workspaceId: string;
    batchId: string;
    connectionId: string;
    chunkSize: number;
  }) =>
    callBackend<{ plan_id: string; batch_state: string; chunks: PostingChunkDto[] }>(
      "posting_start",
      input
    ),
  postingListChunks: (batchId: string) =>
    callBackend<PostingChunkDto[]>("posting_list_chunks", { batchId }),
  postingRetryChunk: (workspaceId: string, batchId: string, chunkId: string, connectionId: string) =>
    callBackend<PostingChunkDto>("posting_retry_chunk", {
      workspaceId,
      batchId,
      chunkId,
      connectionId,
    }),

  reconciliationList: (batchId: string) =>
    callBackend<ReconciliationDto[]>("reconciliation_list", { batchId }),
  reconciliationRecordManual: (input: {
    workspaceId: string;
    batchId: string;
    chunkId: string | null;
    outcome:
      | "ConfirmedImported"
      | "ConfirmedRejected"
      | "PartiallyImported"
      | "ManualVerificationRequired";
    confirmedCount: number;
    rejectedCount: number;
    note: string;
  }) => callBackend<ReconciliationDto>("reconciliation_record_manual", input),
  reconciliationCreateReversal: (workspaceId: string, batchId: string, reversalDate: string) =>
    callBackend<BatchDto>("reconciliation_create_reversal", {
      workspaceId,
      batchId,
      reversalDate,
    }),

  // Audit, Multi-Company, GST Prep, Forensics & Encrypted Backup
  workspaceCompanySummaries: (workspaceId: string) =>
    callBackend<CompanySummaryDto[]>("workspace_company_summaries", { workspaceId }),
  reconciliationTwoWayDiffXml: (batchId: string, tallyDaybookXmlPath: string) =>
    callBackend<TwoWayDiffReportDto>("reconciliation_two_way_diff_xml", {
      batchId,
      tallyDaybookXmlPath,
    }),
  reconciliationCrossBatchDuplicates: (batchId: string) =>
    callBackend<DuplicateForensicReportDto>("reconciliation_cross_batch_duplicates", { batchId }),
  gstGenerateGstr1Report: (batchId: string) =>
    callBackend<Gstr1ReportDto>("gst_generate_gstr1_report", { batchId }),
  gstReconcileGstr2bCsv: (batchId: string, gstr2bCsvPath: string) =>
    callBackend<Gstr2bReconciliationReportDto>("gst_reconcile_gstr2b_csv", {
      batchId,
      gstr2bCsvPath,
    }),
  batchExportAuditPack: (batchId: string, destZipPath: string) =>
    callBackend<AuditPackExportResultDto>("batch_export_audit_pack", { batchId, destZipPath }),
  auditList: (workspaceId: string, limit: number) =>
    callBackend<AuditEventDto[]>("audit_list", { workspaceId, limit }),
  backupCreate: (destPath: string) =>
    callBackend<BackupManifestDto>("backup_create", { destPath }),
  backupVerify: (backupPath: string) =>
    callBackend<boolean>("backup_verify", { backupPath }),
  backupCreateEncrypted: (destPath: string, passphrase: string) =>
    callBackend<EncryptedBackupManifestDto>("backup_create_encrypted", { destPath, passphrase }),
  backupVerifyEncrypted: (encPath: string, passphrase: string) =>
    callBackend<boolean>("backup_verify_encrypted", { encPath, passphrase }),
};
