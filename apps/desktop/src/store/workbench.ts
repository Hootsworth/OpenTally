import { create } from "zustand";
import { api, isTauriRuntime } from "../api/tauri";
import type {
  AuditEventDto,
  AuditPackExportResultDto,
  BatchDto,
  BulkEditOperationDto,
  CompanyProfileDto,
  CompanySummaryDto,
  ConnectionTestDto,
  DuplicateForensicReportDto,
  ExportResultDto,
  Gstr1ReportDto,
  Gstr2bReconciliationReportDto,
  IngestionResultDto,
  MappingTemplateDto,
  MasterDto,
  MasterMatchSuggestionDto,
  NarrationRuleDto,
  PostingChunkDto,
  PresetMatchDto,
  ProgressEventDto,
  ReconciliationDto,
  RunningBalanceDiscrepancyDto,
  SourceFileInspectionDto,
  SourceRowDto,
  TallyConnectionDto,
  TwoWayDiffReportDto,
  ValidationIssueDto,
  VoucherDto,
  VoucherInlineEditInputDto,
  WorkspaceDto,
} from "../types/ipc";

const DEFAULT_STARTER_BANK_RULES: NarrationRuleDto[] = [
  {
    id: "bank-atm-cash",
    name: "ATM / Cash Withdrawal",
    priority: 10,
    match_kind: "Regex",
    pattern: "\\b(atm|nwd|atw|cash wdl)\\b",
    direction_filter: "Debit",
    target_voucher_type: "Contra",
    target_ledger: "Cash",
    enabled: true,
  },
  {
    id: "bank-charges",
    name: "Bank & SMS Charges",
    priority: 20,
    match_kind: "Regex",
    pattern: "(bank charge|sms alert|service chg|annual fee|debit card fee)",
    direction_filter: "Debit",
    target_voucher_type: "Payment",
    target_ledger: "Bank Charges",
    enabled: true,
  },
  {
    id: "bank-interest",
    name: "Bank Interest Credit",
    priority: 30,
    match_kind: "Contains",
    pattern: "INT.PD",
    direction_filter: "Credit",
    target_voucher_type: "Receipt",
    target_ledger: "Interest Received",
    enabled: true,
  },
  {
    id: "bank-gst-tax",
    name: "GST / Statutory Tax Challan",
    priority: 40,
    match_kind: "Regex",
    pattern: "\\b(gst|cbic|tin|income tax|challan|tds)\\b",
    direction_filter: "Debit",
    target_voucher_type: "Payment",
    target_ledger: "Duties & Taxes",
    enabled: true,
  },
];

export type ScreenId =
  | "dashboard"
  | "import-studio"
  | "mapping"
  | "source-preview"
  | "grouping"
  | "vouchers"
  | "validation"
  | "masters"
  | "batches"
  | "posting"
  | "reconciliation"
  | "connections"
  | "settings";

interface WorkbenchState {
  activeScreen: ScreenId;
  busy: boolean;
  error: string | null;
  notice: string | null;
  progress: ProgressEventDto | null;
  activeOperationId: string | null;
  canUndo: boolean;
  canRedo: boolean;

  workspaces: WorkspaceDto[];
  activeWorkspaceId: string | null;
  companies: CompanyProfileDto[];
  companySummaries: CompanySummaryDto[];
  activeCompanyId: string | null;

  inspection: SourceFileInspectionDto | null;
  selectedWorksheetId: string | null;
  headerRow1based: number | null;
  ingestionResult: IngestionResultDto | null;
  sourceRows: SourceRowDto[];

  templates: MappingTemplateDto[];
  activeMappingVersionId: string | null;
  presets: PresetMatchDto[];
  narrationRules: NarrationRuleDto[];
  balanceDiscrepancies: RunningBalanceDiscrepancyDto[];

  vouchers: VoucherDto[];
  selectedVoucherId: string | null;
  issues: ValidationIssueDto[];
  masters: MasterDto[];
  masterSuggestions: MasterMatchSuggestionDto[];

  batches: BatchDto[];
  activeBatchId: string | null;
  lastExport: ExportResultDto | null;
  lastAuditPack: AuditPackExportResultDto | null;
  gstr1Report: Gstr1ReportDto | null;
  gstr2bReport: Gstr2bReconciliationReportDto | null;
  twoWayDiff: TwoWayDiffReportDto | null;
  duplicateForensics: DuplicateForensicReportDto | null;
  postingChunks: PostingChunkDto[];
  reconciliations: ReconciliationDto[];

  connections: TallyConnectionDto[];
  activeConnectionId: string | null;
  connectionTest: ConnectionTestDto | null;
  auditEvents: AuditEventDto[];

  setScreen: (s: ScreenId) => void;
  clearMessages: () => void;
  setError: (msg: string | null) => void;
  setNotice: (msg: string | null) => void;
  setProgress: (p: ProgressEventDto | null) => void;
  cancelActiveOperation: () => Promise<void>;
  jumpToVoucher: (voucherId: string) => void;

  loadWorkspaces: () => Promise<void>;
  selectWorkspace: (workspaceId: string) => Promise<void>;
  loadCompanySummaries: () => Promise<void>;
  selectCompany: (companyId: string | null) => Promise<void>;
  createWorkspace: (name: string, description: string) => Promise<void>;
  createCompany: (input: {
    displayName: string;
    tallyCompanyName: string;
    defaultCurrency: string;
    currencyScale: number;
    fiscalYearStart: string | null;
    fiscalYearEnd: string | null;
  }) => Promise<void>;

  inspectSourceFile: (filePath: string) => Promise<void>;
  selectWorksheet: (worksheetId: string, headerRow: number | null) => void;
  ingestSelectedWorksheet: () => Promise<void>;
  loadSourceRows: (offset: number, limit: number) => Promise<void>;

  saveAndRunMapping: (input: {
    name: string;
    dateLocale: string;
    numberLocale: string;
    defaultVoucherType: string | null;
    groupingStrategy: string;
    fieldMappings: Array<{
      target: string;
      col_index: number;
      col_name: string;
      constant_value?: string | null;
      default_value?: string | null;
      required: boolean;
    }>;
  }) => Promise<void>;

  loadPresets: (headers: string[] | null) => Promise<void>;
  setNarrationRules: (rules: NarrationRuleDto[]) => void;
  applyBankNarrationRules: (bankLedgerName: string) => Promise<void>;
  verifyBankRunningBalance: (
    debitCol: number | null,
    creditCol: number | null,
    balanceCol: number,
    numberLocale: string
  ) => Promise<void>;
  importPortableTemplate: (filePath: string) => Promise<string | null>;
  exportPortableTemplate: (input: {
    name: string;
    description: string;
    category: string;
    specJson: string;
    destPath: string;
  }) => Promise<void>;

  splitVoucher: (voucherId: string, splitRowIds: string[]) => Promise<void>;
  mergeVouchers: (targetVoucherId: string, sourceVoucherIds: string[]) => Promise<void>;
  updateVoucherInline: (input: VoucherInlineEditInputDto) => Promise<void>;
  bulkEditVouchers: (voucherIds: string[], operation: BulkEditOperationDto, label: string) => Promise<void>;
  undoVouchers: () => Promise<void>;
  redoVouchers: () => Promise<void>;
  resolveIssue: (issueId: string, newStatus: "Resolved" | "AcknowledgedWarning", note: string) => Promise<void>;
  bulkAcknowledgeWarnings: (codeFilter?: string | null) => Promise<void>;
  importMastersCsv: (csvPath: string) => Promise<void>;
  analyzeMasters: () => Promise<void>;
  approveMasterMapping: (
    sourceLedgerName: string,
    targetLedgerName: string,
    masterId: string | null,
    proposeParentGroup: string | null
  ) => Promise<void>;

  createBatch: (name: string) => Promise<void>;
  selectBatch: (batchId: string) => Promise<void>;
  approveBatch: (batchId: string, warningsAcknowledged: boolean, approvedBy: string, notes: string) => Promise<void>;
  exportBatch: (batchId: string, destPath: string, format: "TallyXml" | "TallyJson" | "AuditCsv", scope: "FullBatch" | "VouchersOnly" | "MastersOnly") => Promise<void>;
  exportAuditPack: (batchId: string, destZipPath: string) => Promise<void>;
  generateGstr1Report: (batchId: string) => Promise<void>;
  reconcileGstr2b: (batchId: string, gstr2bCsvPath: string) => Promise<void>;
  runTwoWayDiff: (batchId: string, daybookXmlPath: string) => Promise<void>;
  runDuplicateForensics: (batchId: string) => Promise<void>;

  saveConnection: (input: Omit<TallyConnectionDto, "id" | "workspace_id"> & { id?: string }) => Promise<void>;
  testConnection: (connectionId: string) => Promise<void>;
  fetchMastersFromTally: (connectionId: string) => Promise<void>;
  startPosting: (batchId: string, connectionId: string, chunkSize: number) => Promise<void>;
  retryChunk: (batchId: string, chunkId: string, connectionId: string) => Promise<void>;
  recordManualReconciliation: (
    batchId: string,
    chunkId: string | null,
    outcome: "ConfirmedImported" | "ConfirmedRejected" | "PartiallyImported" | "ManualVerificationRequired",
    confirmedCount: number,
    rejectedCount: number,
    note: string
  ) => Promise<void>;
  createReversalBatch: (batchId: string, reversalDate: string) => Promise<void>;
  loadAuditEvents: () => Promise<void>;
}

export const useWorkbench = create<WorkbenchState>((set, get) => ({
  activeScreen: "dashboard",
  busy: false,
  error: null,
  notice: null,
  progress: null,
  activeOperationId: null,
  canUndo: false,
  canRedo: false,

  workspaces: [],
  activeWorkspaceId: null,
  companies: [],
  companySummaries: [],
  activeCompanyId: null,

  inspection: null,
  selectedWorksheetId: null,
  headerRow1based: 1,
  ingestionResult: null,
  sourceRows: [],

  templates: [],
  activeMappingVersionId: null,
  presets: [],
  narrationRules: DEFAULT_STARTER_BANK_RULES,
  balanceDiscrepancies: [],

  vouchers: [],
  selectedVoucherId: null,
  issues: [],
  masters: [],
  masterSuggestions: [],

  batches: [],
  activeBatchId: null,
  lastExport: null,
  lastAuditPack: null,
  gstr1Report: null,
  gstr2bReport: null,
  twoWayDiff: null,
  duplicateForensics: null,
  postingChunks: [],
  reconciliations: [],

  connections: [],
  activeConnectionId: null,
  connectionTest: null,
  auditEvents: [],

  setScreen: (s) => set({ activeScreen: s, error: null }),
  clearMessages: () => set({ error: null, notice: null }),
  setError: (msg) => set({ error: msg }),
  setNotice: (msg) => set({ notice: msg }),
  setProgress: (progress) => set({ progress }),
  cancelActiveOperation: async () => {
    const opId = get().activeOperationId ?? get().progress?.operation_id;
    if (!opId) return;
    try {
      await api.operationCancel(opId);
      set({ notice: "Cancellation requested…" });
    } catch (e) {
      set({ error: String(e) });
    }
  },
  jumpToVoucher: (voucherId) =>
    set({ activeScreen: "vouchers", selectedVoucherId: voucherId, error: null }),

  loadWorkspaces: async () => {
    set({ busy: true, error: null });
    try {
      const workspaces = await api.workspaceList();
      const firstId = get().activeWorkspaceId ?? workspaces[0]?.id ?? null;
      set({ workspaces, activeWorkspaceId: firstId, busy: false });
      if (firstId) {
        await get().selectWorkspace(firstId);
      }
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  selectWorkspace: async (workspaceId) => {
    set({ busy: true, error: null, activeWorkspaceId: workspaceId });
    try {
      const [companies, companySummaries, templates, batches, connections, auditEvents] = await Promise.all([
        api.companyList(workspaceId),
        api.workspaceCompanySummaries(workspaceId),
        api.mappingListTemplates(workspaceId),
        api.batchList(workspaceId),
        api.connectionList(workspaceId),
        api.auditList(workspaceId, 100),
      ]);
      const activeCompanyId = companies[0]?.id ?? null;
      const masters = activeCompanyId ? await api.masterList(activeCompanyId) : [];
      set({
        companies,
        companySummaries,
        activeCompanyId,
        templates,
        activeMappingVersionId: templates[0]?.version_id ?? null,
        batches,
        activeBatchId: batches[0]?.id ?? null,
        connections,
        activeConnectionId: connections[0]?.id ?? null,
        masters,
        auditEvents,
        busy: false,
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  loadCompanySummaries: async () => {
    const wsId = get().activeWorkspaceId;
    if (!wsId) return;
    try {
      const companySummaries = await api.workspaceCompanySummaries(wsId);
      set({ companySummaries });
    } catch (e) {
      set({ error: String(e) });
    }
  },

  selectCompany: async (companyId) => {
    set({ activeCompanyId: companyId, error: null });
    if (!companyId) {
      set({ masters: [] });
      return;
    }
    try {
      const masters = await api.masterList(companyId);
      set({ masters });
    } catch (e) {
      set({ error: String(e) });
    }
  },

  createWorkspace: async (name, description) => {
    set({ busy: true, error: null });
    try {
      const ws = await api.workspaceCreate(name, description);
      const workspaces = await api.workspaceList();
      set({ workspaces, activeWorkspaceId: ws.id, busy: false, notice: `Created workspace '${ws.name}'` });
      await get().selectWorkspace(ws.id);
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  createCompany: async (input) => {
    const wsId = get().activeWorkspaceId;
    if (!wsId) {
      set({ error: "Create or select a workspace first" });
      return;
    }
    set({ busy: true, error: null });
    try {
      const co = await api.companyCreate({ workspaceId: wsId, ...input });
      const [companies, companySummaries] = await Promise.all([
        api.companyList(wsId),
        api.workspaceCompanySummaries(wsId),
      ]);
      set({
        companies,
        companySummaries,
        activeCompanyId: co.id,
        busy: false,
        notice: `Configured company '${co.display_name}'`,
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  inspectSourceFile: async (filePath) => {
    const wsId = get().activeWorkspaceId;
    if (!wsId) {
      set({ error: "Select a workspace before importing files" });
      return;
    }
    set({ busy: true, error: null });
    try {
      const inspection = await api.sourceFileInspect(wsId, filePath);
      const firstSheet = inspection.worksheets[0] ?? null;
      set({
        inspection,
        selectedWorksheetId: firstSheet?.id ?? null,
        headerRow1based: firstSheet?.detected_header_row ?? 1,
        busy: false,
        notice: `Inspected '${inspection.file_name}' (${inspection.worksheets.length} sheet(s))`,
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  selectWorksheet: (worksheetId, headerRow) => {
    set({ selectedWorksheetId: worksheetId, headerRow1based: headerRow });
  },

  ingestSelectedWorksheet: async () => {
    const { activeWorkspaceId, activeCompanyId, inspection, selectedWorksheetId, headerRow1based } = get();
    if (!activeWorkspaceId || !activeCompanyId || !inspection || !selectedWorksheetId) {
      set({ error: "Select workspace, company, file, and worksheet first" });
      return;
    }
    set({ busy: true, error: null, activeOperationId: selectedWorksheetId });
    try {
      const res = await api.importIngestWorksheet({
        workspaceId: activeWorkspaceId,
        companyId: activeCompanyId,
        sourceFileId: inspection.source_file_id,
        worksheetId: selectedWorksheetId,
        headerRow1based,
      });
      const sourceRows = await api.sourceRowsList(selectedWorksheetId, 0, 500);
      set({
        ingestionResult: res,
        sourceRows,
        busy: false,
        progress: null,
        activeOperationId: null,
        canUndo: false,
        canRedo: false,
        notice: `Ingested ${res.data_rows} data rows (${res.blank_rows} blank, ${res.malformed_rows} malformed)`,
      });
    } catch (e) {
      set({ busy: false, progress: null, activeOperationId: null, error: String(e) });
    }
  },

  loadSourceRows: async (offset, limit) => {
    const sheetId = get().selectedWorksheetId;
    if (!sheetId) return;
    set({ busy: true, error: null });
    try {
      const sourceRows = await api.sourceRowsList(sheetId, offset, limit);
      set({ sourceRows, busy: false });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  saveAndRunMapping: async (input) => {
    const { activeWorkspaceId, companies, activeCompanyId, inspection, selectedWorksheetId, headerRow1based, ingestionResult } = get();
    if (!activeWorkspaceId || !ingestionResult || !inspection || !selectedWorksheetId) {
      set({ error: "Ingest a worksheet before running mapping & validation" });
      return;
    }
    const sheet = inspection.worksheets.find((w) => w.id === selectedWorksheetId);
    const company = companies.find((c) => c.id === activeCompanyId);
    set({ busy: true, error: null });
    try {
      const tpl = await api.mappingSaveTemplate({
        workspaceId: activeWorkspaceId,
        name: input.name,
        description: "Saved from openTally Mapping Studio",
        worksheetName: sheet?.sheet_name ?? "Sheet1",
        headerRow1based,
        headerless: headerRow1based === null,
        dateLocale: input.dateLocale,
        numberLocale: input.numberLocale,
        defaultCurrency: company?.default_currency ?? "INR",
        defaultVoucherType: input.defaultVoucherType,
        groupingStrategy: input.groupingStrategy,
        fieldMappings: input.fieldMappings,
      });
      const res = await api.importRunPipeline({
        importJobId: ingestionResult.import_job_id,
        mappingVersionId: tpl.version_id,
        groupingStrategy: input.groupingStrategy,
      });
      const templates = await api.mappingListTemplates(activeWorkspaceId);
      set({
        templates,
        activeMappingVersionId: tpl.version_id,
        vouchers: res.vouchers,
        selectedVoucherId: res.vouchers[0]?.id ?? null,
        issues: res.issues,
        busy: false,
        notice: `Normalized & grouped ${res.vouchers.length} vouchers (${res.error_count} error(s), ${res.warning_count} warning(s))`,
      });
      if (activeCompanyId) {
        await get().analyzeMasters();
      }
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  loadPresets: async (headers) => {
    if (!isTauriRuntime()) return;
    try {
      const presets = await api.presetsList(headers);
      set({ presets });
    } catch (e) {
      set({ error: String(e) });
    }
  },

  setNarrationRules: (narrationRules) => set({ narrationRules }),

  applyBankNarrationRules: async (bankLedgerName) => {
    const wsId = get().activeWorkspaceId;
    const jobId = get().ingestionResult?.import_job_id;
    const rules = get().narrationRules;
    if (!wsId || !jobId) return;
    set({ busy: true, error: null });
    try {
      const res = await api.bankApplyNarrationRules(wsId, jobId, bankLedgerName, rules);
      set({
        vouchers: res.vouchers,
        issues: res.issues,
        canUndo: res.can_undo,
        canRedo: res.can_redo,
        busy: false,
        notice: `Bank narration rules updated ${res.modified_count} voucher(s)`,
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  verifyBankRunningBalance: async (debitCol, creditCol, balanceCol, numberLocale) => {
    const worksheetId = get().selectedWorksheetId;
    if (!worksheetId) return;
    set({ busy: true, error: null });
    try {
      const balanceDiscrepancies = await api.bankVerifyRunningBalance({
        worksheetId,
        debitCol,
        creditCol,
        balanceCol,
        numberLocale,
      });
      set({
        balanceDiscrepancies,
        busy: false,
        notice:
          balanceDiscrepancies.length === 0
            ? "Running bank balance verified cleanly with zero discrepancies"
            : `Detected ${balanceDiscrepancies.length} running balance discrepancy row(s)`,
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  importPortableTemplate: async (filePath) => {
    const wsId = get().activeWorkspaceId;
    if (!wsId) return null;
    set({ busy: true, error: null });
    try {
      const res = await api.templateImportPortable(wsId, filePath);
      const templates = await api.mappingListTemplates(wsId);
      set({
        templates,
        activeMappingVersionId: res.template.version_id,
        narrationRules: res.narration_rules.length > 0 ? res.narration_rules : get().narrationRules,
        busy: false,
        notice: `Imported portable template '${res.template.name}'`,
      });
      return res.template.spec_json;
    } catch (e) {
      set({ busy: false, error: String(e) });
      return null;
    }
  },

  exportPortableTemplate: async (input) => {
    set({ busy: true, error: null });
    try {
      const savedPath = await api.templateExportPortable({
        ...input,
        narrationRules: get().narrationRules,
      });
      set({ busy: false, notice: `Exported portable template to ${savedPath}` });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  splitVoucher: async (voucherId, splitRowIds) => {
    const jobId = get().ingestionResult?.import_job_id;
    if (!jobId) return;
    set({ busy: true, error: null });
    try {
      const vouchers = await api.groupingSplitVoucher(jobId, voucherId, splitRowIds);
      const issues = await api.validationListIssues(jobId);
      set({ vouchers, issues, canUndo: true, canRedo: false, busy: false, notice: "Split voucher group" });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  mergeVouchers: async (targetVoucherId, sourceVoucherIds) => {
    const jobId = get().ingestionResult?.import_job_id;
    if (!jobId) return;
    set({ busy: true, error: null });
    try {
      const vouchers = await api.groupingMergeVouchers(jobId, targetVoucherId, sourceVoucherIds);
      const issues = await api.validationListIssues(jobId);
      set({ vouchers, issues, canUndo: true, canRedo: false, busy: false, notice: "Merged voucher groups" });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  updateVoucherInline: async (input) => {
    const wsId = get().activeWorkspaceId;
    const jobId = get().ingestionResult?.import_job_id;
    if (!wsId || !jobId) return;
    set({ busy: true, error: null });
    try {
      const res = await api.voucherUpdateInline(wsId, jobId, input);
      set({
        vouchers: res.vouchers,
        issues: res.issues,
        canUndo: res.can_undo,
        canRedo: res.can_redo,
        busy: false,
        notice: `Saved inline edits (${res.issues.filter((i) => i.severity === "Error" && i.resolution_status === "Open").length} open error(s))`,
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  bulkEditVouchers: async (voucherIds, operation, label) => {
    const wsId = get().activeWorkspaceId;
    const jobId = get().ingestionResult?.import_job_id;
    if (!wsId || !jobId) return;
    set({ busy: true, error: null });
    try {
      const res = await api.voucherBulkEdit(wsId, jobId, voucherIds, operation);
      set({
        vouchers: res.vouchers,
        issues: res.issues,
        canUndo: res.can_undo,
        canRedo: res.can_redo,
        busy: false,
        notice: `${label}: updated ${res.modified_count} voucher(s)`,
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  undoVouchers: async () => {
    const wsId = get().activeWorkspaceId;
    const jobId = get().ingestionResult?.import_job_id;
    if (!wsId || !jobId) return;
    set({ busy: true, error: null });
    try {
      const res = await api.voucherUndo(wsId, jobId);
      set({
        vouchers: res.vouchers,
        issues: res.issues,
        canUndo: res.can_undo,
        canRedo: res.can_redo,
        busy: false,
        notice: "Undid last voucher change",
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  redoVouchers: async () => {
    const wsId = get().activeWorkspaceId;
    const jobId = get().ingestionResult?.import_job_id;
    if (!wsId || !jobId) return;
    set({ busy: true, error: null });
    try {
      const res = await api.voucherRedo(wsId, jobId);
      set({
        vouchers: res.vouchers,
        issues: res.issues,
        canUndo: res.can_undo,
        canRedo: res.can_redo,
        busy: false,
        notice: "Redid voucher change",
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  resolveIssue: async (issueId, newStatus, note) => {
    const wsId = get().activeWorkspaceId;
    const jobId = get().ingestionResult?.import_job_id;
    if (!wsId || !jobId) return;
    set({ busy: true, error: null });
    try {
      await api.validationResolveIssue({ workspaceId: wsId, importJobId: jobId, issueId, newStatus, note });
      const issues = await api.validationListIssues(jobId);
      set({ issues, busy: false, notice: `Issue marked ${newStatus}` });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  bulkAcknowledgeWarnings: async (codeFilter = null) => {
    const wsId = get().activeWorkspaceId;
    const jobId = get().ingestionResult?.import_job_id;
    if (!wsId || !jobId) return;
    set({ busy: true, error: null });
    try {
      const count = await api.validationBulkAcknowledgeWarnings({
        workspaceId: wsId,
        importJobId: jobId,
        codeFilter: codeFilter ?? null,
        note: "Bulk acknowledged by operator",
      });
      const issues = await api.validationListIssues(jobId);
      set({ issues, busy: false, notice: `Acknowledged ${count} open warning(s)` });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  importMastersCsv: async (csvPath) => {
    const coId = get().activeCompanyId;
    if (!coId) return;
    set({ busy: true, error: null });
    try {
      const masters = await api.masterImportCsv(coId, csvPath);
      set({ masters, busy: false, notice: `Loaded ${masters.length} master(s)` });
      if (get().ingestionResult) {
        await get().analyzeMasters();
      }
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  analyzeMasters: async () => {
    const coId = get().activeCompanyId;
    const jobId = get().ingestionResult?.import_job_id;
    if (!coId || !jobId) return;
    try {
      const masterSuggestions = await api.masterAnalyzeJobLedgers(coId, jobId);
      set({ masterSuggestions });
    } catch (e) {
      set({ error: String(e) });
    }
  },

  approveMasterMapping: async (sourceLedgerName, targetLedgerName, masterId, proposeParentGroup) => {
    const { activeWorkspaceId, activeCompanyId, ingestionResult } = get();
    if (!activeWorkspaceId || !activeCompanyId || !ingestionResult) return;
    set({ busy: true, error: null });
    try {
      const vouchers = await api.masterApproveMapping({
        workspaceId: activeWorkspaceId,
        companyId: activeCompanyId,
        importJobId: ingestionResult.import_job_id,
        sourceLedgerName,
        targetLedgerName,
        masterId,
        proposeParentGroup,
      });
      const [issues, masters, masterSuggestions] = await Promise.all([
        api.validationListIssues(ingestionResult.import_job_id),
        api.masterList(activeCompanyId),
        api.masterAnalyzeJobLedgers(activeCompanyId, ingestionResult.import_job_id),
      ]);
      set({
        vouchers,
        issues,
        masters,
        masterSuggestions,
        busy: false,
        notice: `Approved mapping '${sourceLedgerName}' -> '${targetLedgerName}'`,
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  createBatch: async (name) => {
    const { activeWorkspaceId, activeCompanyId, ingestionResult } = get();
    if (!activeWorkspaceId || !activeCompanyId || !ingestionResult) {
      set({ error: "Complete ingestion and validation before creating a batch" });
      return;
    }
    set({ busy: true, error: null });
    try {
      const batch = await api.batchCreate({
        workspaceId: activeWorkspaceId,
        companyId: activeCompanyId,
        importJobId: ingestionResult.import_job_id,
        name,
      });
      const batches = await api.batchList(activeWorkspaceId);
      set({ batches, activeBatchId: batch.id, busy: false, notice: `Created batch '${batch.name}' (${batch.state})` });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  selectBatch: async (batchId) => {
    set({ activeBatchId: batchId, error: null });
    try {
      const [postingChunks, reconciliations] = await Promise.all([
        api.postingListChunks(batchId),
        api.reconciliationList(batchId),
      ]);
      set({ postingChunks, reconciliations });
    } catch (e) {
      set({ error: String(e) });
    }
  },

  approveBatch: async (batchId, warningsAcknowledged, approvedBy, notes) => {
    const wsId = get().activeWorkspaceId;
    if (!wsId) return;
    set({ busy: true, error: null });
    try {
      const updated = await api.batchApprove({
        workspaceId: wsId,
        batchId,
        warningsAcknowledged,
        approvedBy,
        notes,
      });
      const batches = await api.batchList(wsId);
      set({ batches, activeBatchId: updated.id, busy: false, notice: `Approved batch '${updated.name}'` });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  exportBatch: async (batchId, destPath, format, scope) => {
    const wsId = get().activeWorkspaceId;
    if (!wsId) return;
    set({ busy: true, error: null });
    try {
      const lastExport = await api.batchExport({ workspaceId: wsId, batchId, destPath, format, scope });
      const batches = await api.batchList(wsId);
      set({ batches, lastExport, busy: false, notice: `Exported ${lastExport.record_count} record(s) to ${lastExport.file_path}` });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  exportAuditPack: async (batchId, destZipPath) => {
    set({ busy: true, error: null });
    try {
      const lastAuditPack = await api.batchExportAuditPack(batchId, destZipPath);
      set({
        lastAuditPack,
        busy: false,
        notice: `Exported CA Audit Pack (${lastAuditPack.manifest.entries.length} artifacts, ${lastAuditPack.zip_byte_size} bytes)`,
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  generateGstr1Report: async (batchId) => {
    set({ busy: true, error: null });
    try {
      const gstr1Report = await api.gstGenerateGstr1Report(batchId);
      set({
        gstr1Report,
        busy: false,
        notice: `Generated GSTR-1 summary: B2B=${gstr1Report.b2b.length}, B2C=${gstr1Report.b2c_summary.length}, CDNR=${gstr1Report.cdnr.length}`,
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  reconcileGstr2b: async (batchId, gstr2bCsvPath) => {
    set({ busy: true, error: null });
    try {
      const gstr2bReport = await api.gstReconcileGstr2bCsv(batchId, gstr2bCsvPath);
      set({
        gstr2bReport,
        busy: false,
        notice: `GSTR-2B reconcile: ${gstr2bReport.matched_count} matched, ${gstr2bReport.tax_mismatch_count} mismatch(es)`,
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  runTwoWayDiff: async (batchId, daybookXmlPath) => {
    set({ busy: true, error: null });
    try {
      const twoWayDiff = await api.reconciliationTwoWayDiffXml(batchId, daybookXmlPath);
      set({
        twoWayDiff,
        busy: false,
        notice: `Two-Way Diff: ${twoWayDiff.matched_count} matched, ${twoWayDiff.mismatch_count} mismatch(es), ${twoWayDiff.missing_in_tally_count} missing in Tally`,
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  runDuplicateForensics: async (batchId) => {
    set({ busy: true, error: null });
    try {
      const duplicateForensics = await api.reconciliationCrossBatchDuplicates(batchId);
      set({
        duplicateForensics,
        busy: false,
        notice: `Cross-batch scan finished: ${duplicateForensics.findings.length} potential duplicate(s) found`,
      });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  saveConnection: async (input) => {
    const wsId = get().activeWorkspaceId;
    if (!wsId) return;
    set({ busy: true, error: null });
    try {
      const saved = await api.connectionSave({ workspace_id: wsId, ...input });
      const connections = await api.connectionList(wsId);
      set({ connections, activeConnectionId: saved.id, busy: false, notice: `Saved connection '${saved.name}'` });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  testConnection: async (connectionId) => {
    const wsId = get().activeWorkspaceId;
    if (!wsId) return;
    set({ busy: true, error: null });
    try {
      const connectionTest = await api.connectionTest(connectionId, wsId);
      set({ connectionTest, busy: false, notice: connectionTest.notes });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  fetchMastersFromTally: async (connectionId) => {
    const { activeWorkspaceId, activeCompanyId } = get();
    if (!activeWorkspaceId || !activeCompanyId) return;
    set({ busy: true, error: null });
    try {
      const masters = await api.connectionFetchMasters(connectionId, activeWorkspaceId, activeCompanyId);
      set({ masters, busy: false, notice: `Fetched ${masters.length} master(s) from Tally` });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  startPosting: async (batchId, connectionId, chunkSize) => {
    const wsId = get().activeWorkspaceId;
    if (!wsId) return;
    set({ busy: true, error: null, activeOperationId: batchId });
    try {
      const res = await api.postingStart({ workspaceId: wsId, batchId, connectionId, chunkSize });
      const [batches, reconciliations] = await Promise.all([
        api.batchList(wsId),
        api.reconciliationList(batchId),
      ]);
      set({
        batches,
        postingChunks: res.chunks,
        reconciliations,
        busy: false,
        progress: null,
        activeOperationId: null,
        notice: `Posting finished with batch state: ${res.batch_state}`,
      });
    } catch (e) {
      set({ busy: false, progress: null, activeOperationId: null, error: String(e) });
    }
  },

  retryChunk: async (batchId, chunkId, connectionId) => {
    const wsId = get().activeWorkspaceId;
    if (!wsId) return;
    set({ busy: true, error: null });
    try {
      await api.postingRetryChunk(wsId, batchId, chunkId, connectionId);
      await get().selectBatch(batchId);
      set({ busy: false, notice: "Retried failed chunk" });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  recordManualReconciliation: async (batchId, chunkId, outcome, confirmedCount, rejectedCount, note) => {
    const wsId = get().activeWorkspaceId;
    if (!wsId) return;
    set({ busy: true, error: null });
    try {
      await api.reconciliationRecordManual({
        workspaceId: wsId,
        batchId,
        chunkId,
        outcome,
        confirmedCount,
        rejectedCount,
        note,
      });
      const batches = await api.batchList(wsId);
      await get().selectBatch(batchId);
      set({ batches, busy: false, notice: `Recorded reconciliation: ${outcome}` });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  createReversalBatch: async (batchId, reversalDate) => {
    const wsId = get().activeWorkspaceId;
    if (!wsId) return;
    set({ busy: true, error: null });
    try {
      const rev = await api.reconciliationCreateReversal(wsId, batchId, reversalDate);
      const batches = await api.batchList(wsId);
      set({ batches, activeBatchId: rev.id, busy: false, notice: `Created reversal draft batch '${rev.name}'` });
    } catch (e) {
      set({ busy: false, error: String(e) });
    }
  },

  loadAuditEvents: async () => {
    const wsId = get().activeWorkspaceId;
    if (!wsId) return;
    try {
      const auditEvents = await api.auditList(wsId, 200);
      set({ auditEvents });
    } catch (e) {
      set({ error: String(e) });
    }
  },
}));
