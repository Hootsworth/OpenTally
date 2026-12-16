-- openTally Initial Schema (v1)
-- Enforces foreign keys, decimal-safe TEXT monetary columns (zero REAL),
-- append-only audit_events triggers, and indexed lookup paths.

CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    applied_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS workspaces (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS company_profiles (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE RESTRICT,
    display_name TEXT NOT NULL,
    tally_company_name TEXT NOT NULL,
    default_currency TEXT NOT NULL DEFAULT 'INR',
    currency_scale INTEGER NOT NULL DEFAULT 2 CHECK (currency_scale BETWEEN 0 AND 8),
    fiscal_year_start TEXT,
    fiscal_year_end TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tally_connection_profiles (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE RESTRICT,
    name TEXT NOT NULL,
    host TEXT NOT NULL DEFAULT '127.0.0.1',
    port INTEGER NOT NULL DEFAULT 9000 CHECK (port BETWEEN 1 AND 65535),
    use_tls INTEGER NOT NULL DEFAULT 0 CHECK (use_tls IN (0, 1)),
    allow_lan INTEGER NOT NULL DEFAULT 0 CHECK (allow_lan IN (0, 1)),
    lan_warning_acknowledged INTEGER NOT NULL DEFAULT 0 CHECK (lan_warning_acknowledged IN (0, 1)),
    release_profile TEXT NOT NULL DEFAULT 'TallyPrime_1_to_6',
    connect_timeout_ms INTEGER NOT NULL DEFAULT 5000,
    request_timeout_ms INTEGER NOT NULL DEFAULT 30000,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS source_files (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE RESTRICT,
    file_name TEXT NOT NULL,
    canonical_path TEXT NOT NULL,
    format TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    byte_size INTEGER NOT NULL CHECK (byte_size >= 0),
    imported_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS source_worksheets (
    id TEXT PRIMARY KEY,
    source_file_id TEXT NOT NULL REFERENCES source_files(id) ON DELETE CASCADE,
    sheet_name TEXT NOT NULL,
    sheet_index INTEGER NOT NULL CHECK (sheet_index >= 0),
    total_rows INTEGER NOT NULL CHECK (total_rows >= 0),
    total_cols INTEGER NOT NULL CHECK (total_cols >= 0),
    detected_header_row INTEGER,
    headerless INTEGER NOT NULL DEFAULT 0 CHECK (headerless IN (0, 1)),
    headers_json TEXT NOT NULL DEFAULT '[]'
);

CREATE TABLE IF NOT EXISTS source_rows (
    id TEXT PRIMARY KEY,
    worksheet_id TEXT NOT NULL REFERENCES source_worksheets(id) ON DELETE CASCADE,
    row_number INTEGER NOT NULL CHECK (row_number >= 1),
    status TEXT NOT NULL,
    cells_json TEXT NOT NULL,
    diagnostics_json TEXT NOT NULL DEFAULT '[]'
);

CREATE TABLE IF NOT EXISTS mapping_templates (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE RESTRICT,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS mapping_template_versions (
    id TEXT PRIMARY KEY,
    template_id TEXT NOT NULL REFERENCES mapping_templates(id) ON DELETE RESTRICT,
    version_number INTEGER NOT NULL CHECK (version_number >= 1),
    spec_json TEXT NOT NULL,
    created_at TEXT NOT NULL,
    UNIQUE(template_id, version_number)
);

CREATE TABLE IF NOT EXISTS import_jobs (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE RESTRICT,
    company_id TEXT NOT NULL REFERENCES company_profiles(id) ON DELETE RESTRICT,
    source_file_id TEXT NOT NULL REFERENCES source_files(id) ON DELETE RESTRICT,
    worksheet_id TEXT NOT NULL REFERENCES source_worksheets(id) ON DELETE RESTRICT,
    mapping_version_id TEXT REFERENCES mapping_template_versions(id) ON DELETE RESTRICT,
    stage TEXT NOT NULL,
    status TEXT NOT NULL,
    checkpoint_row INTEGER NOT NULL DEFAULT 0,
    total_rows INTEGER NOT NULL DEFAULT 0,
    skipped_rows INTEGER NOT NULL DEFAULT 0,
    error_message TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS batches (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE RESTRICT,
    company_id TEXT NOT NULL REFERENCES company_profiles(id) ON DELETE RESTRICT,
    import_job_id TEXT REFERENCES import_jobs(id) ON DELETE RESTRICT,
    name TEXT NOT NULL,
    state TEXT NOT NULL,
    grouping_strategy_json TEXT NOT NULL DEFAULT '{}',
    total_vouchers INTEGER NOT NULL DEFAULT 0,
    total_debit TEXT NOT NULL DEFAULT '0.00' CHECK (total_debit NOT GLOB '*[^0-9.-]*'),
    total_credit TEXT NOT NULL DEFAULT '0.00' CHECK (total_credit NOT GLOB '*[^0-9.-]*'),
    currency TEXT NOT NULL DEFAULT 'INR',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS canonical_vouchers (
    id TEXT PRIMARY KEY,
    batch_id TEXT REFERENCES batches(id) ON DELETE RESTRICT,
    import_job_id TEXT NOT NULL REFERENCES import_jobs(id) ON DELETE RESTRICT,
    company_id TEXT NOT NULL REFERENCES company_profiles(id) ON DELETE RESTRICT,
    voucher_type TEXT NOT NULL,
    voucher_number TEXT NOT NULL DEFAULT '',
    reference TEXT NOT NULL DEFAULT '',
    voucher_date TEXT NOT NULL,
    party_ledger_name TEXT,
    narration TEXT NOT NULL DEFAULT '',
    currency TEXT NOT NULL DEFAULT 'INR',
    currency_scale INTEGER NOT NULL DEFAULT 2,
    grouping_key TEXT NOT NULL DEFAULT '',
    grouping_explanation TEXT NOT NULL DEFAULT '',
    validation_state TEXT NOT NULL DEFAULT 'Pending',
    posting_state TEXT NOT NULL DEFAULT 'Unposted',
    payload_json TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS voucher_entries (
    id TEXT PRIMARY KEY,
    voucher_id TEXT NOT NULL REFERENCES canonical_vouchers(id) ON DELETE CASCADE,
    entry_index INTEGER NOT NULL CHECK (entry_index >= 0),
    ledger_name TEXT NOT NULL,
    master_id TEXT,
    direction TEXT NOT NULL CHECK (direction IN ('Debit', 'Credit')),
    amount TEXT NOT NULL CHECK (amount NOT GLOB '*[^0-9.]*' AND amount <> ''),
    currency TEXT NOT NULL DEFAULT 'INR',
    is_party_line INTEGER NOT NULL DEFAULT 0 CHECK (is_party_line IN (0, 1))
);

CREATE TABLE IF NOT EXISTS voucher_source_rows (
    voucher_id TEXT NOT NULL REFERENCES canonical_vouchers(id) ON DELETE CASCADE,
    source_row_id TEXT NOT NULL REFERENCES source_rows(id) ON DELETE RESTRICT,
    row_number INTEGER NOT NULL,
    PRIMARY KEY (voucher_id, source_row_id)
);

CREATE TABLE IF NOT EXISTS bill_allocations (
    id TEXT PRIMARY KEY,
    voucher_entry_id TEXT NOT NULL REFERENCES voucher_entries(id) ON DELETE CASCADE,
    bill_type TEXT NOT NULL,
    bill_name TEXT NOT NULL,
    amount TEXT NOT NULL CHECK (amount NOT GLOB '*[^0-9.]*' AND amount <> ''),
    credit_period TEXT
);

CREATE TABLE IF NOT EXISTS cost_centre_allocations (
    id TEXT PRIMARY KEY,
    voucher_entry_id TEXT NOT NULL REFERENCES voucher_entries(id) ON DELETE CASCADE,
    category_name TEXT NOT NULL DEFAULT 'Primary Cost Category',
    cost_centre_name TEXT NOT NULL,
    amount TEXT NOT NULL CHECK (amount NOT GLOB '*[^0-9.]*' AND amount <> '')
);

CREATE TABLE IF NOT EXISTS tax_details (
    id TEXT PRIMARY KEY,
    voucher_id TEXT NOT NULL REFERENCES canonical_vouchers(id) ON DELETE CASCADE,
    tax_regime TEXT NOT NULL DEFAULT 'GST',
    supply_type TEXT NOT NULL DEFAULT '',
    taxable_amount TEXT NOT NULL CHECK (taxable_amount NOT GLOB '*[^0-9.]*'),
    cgst_amount TEXT NOT NULL DEFAULT '0.00' CHECK (cgst_amount NOT GLOB '*[^0-9.]*'),
    sgst_amount TEXT NOT NULL DEFAULT '0.00' CHECK (sgst_amount NOT GLOB '*[^0-9.]*'),
    igst_amount TEXT NOT NULL DEFAULT '0.00' CHECK (igst_amount NOT GLOB '*[^0-9.]*'),
    cess_amount TEXT NOT NULL DEFAULT '0.00' CHECK (cess_amount NOT GLOB '*[^0-9.]*'),
    hsn_sac TEXT
);

CREATE TABLE IF NOT EXISTS inventory_lines (
    id TEXT PRIMARY KEY,
    voucher_id TEXT NOT NULL REFERENCES canonical_vouchers(id) ON DELETE CASCADE,
    stock_item_name TEXT NOT NULL,
    godown_name TEXT,
    unit_name TEXT NOT NULL,
    quantity TEXT NOT NULL CHECK (quantity NOT GLOB '*[^0-9.]*'),
    rate TEXT NOT NULL CHECK (rate NOT GLOB '*[^0-9.]*'),
    amount TEXT NOT NULL CHECK (amount NOT GLOB '*[^0-9.]*')
);

CREATE TABLE IF NOT EXISTS masters (
    id TEXT PRIMARY KEY,
    company_id TEXT NOT NULL REFERENCES company_profiles(id) ON DELETE RESTRICT,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    parent_name TEXT,
    source TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'Existing',
    metadata_json TEXT NOT NULL DEFAULT '{}',
    updated_at TEXT NOT NULL,
    UNIQUE(company_id, kind, name)
);

CREATE TABLE IF NOT EXISTS master_match_decisions (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE RESTRICT,
    company_id TEXT NOT NULL REFERENCES company_profiles(id) ON DELETE RESTRICT,
    source_name TEXT NOT NULL,
    master_kind TEXT NOT NULL,
    decision_kind TEXT NOT NULL,
    resolved_master_id TEXT REFERENCES masters(id) ON DELETE RESTRICT,
    proposed_parent_name TEXT,
    similarity_score_bps INTEGER,
    decided_by TEXT NOT NULL,
    decided_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS validation_issues (
    id TEXT PRIMARY KEY,
    import_job_id TEXT NOT NULL REFERENCES import_jobs(id) ON DELETE CASCADE,
    voucher_id TEXT REFERENCES canonical_vouchers(id) ON DELETE CASCADE,
    source_row_id TEXT REFERENCES source_rows(id) ON DELETE SET NULL,
    cell_ref TEXT,
    field_path TEXT NOT NULL,
    code TEXT NOT NULL,
    severity TEXT NOT NULL CHECK (severity IN ('Error', 'Warning', 'Info')),
    message TEXT NOT NULL,
    rule_id TEXT NOT NULL,
    rule_version TEXT NOT NULL,
    suggested_action TEXT,
    resolution_status TEXT NOT NULL DEFAULT 'Open',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS issue_resolutions (
    id TEXT PRIMARY KEY,
    issue_id TEXT NOT NULL REFERENCES validation_issues(id) ON DELETE CASCADE,
    action_taken TEXT NOT NULL,
    actor TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    resolved_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS batch_items (
    id TEXT PRIMARY KEY,
    batch_id TEXT NOT NULL REFERENCES batches(id) ON DELETE CASCADE,
    voucher_id TEXT NOT NULL REFERENCES canonical_vouchers(id) ON DELETE RESTRICT,
    item_order INTEGER NOT NULL,
    posting_status TEXT NOT NULL DEFAULT 'Pending',
    UNIQUE(batch_id, voucher_id)
);

CREATE TABLE IF NOT EXISTS batch_approvals (
    id TEXT PRIMARY KEY,
    batch_id TEXT NOT NULL REFERENCES batches(id) ON DELETE RESTRICT,
    approved_by TEXT NOT NULL,
    warning_override_acknowledged INTEGER NOT NULL DEFAULT 0 CHECK (warning_override_acknowledged IN (0, 1)),
    notes TEXT NOT NULL DEFAULT '',
    approved_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS posting_plans (
    id TEXT PRIMARY KEY,
    batch_id TEXT NOT NULL REFERENCES batches(id) ON DELETE RESTRICT,
    connection_id TEXT NOT NULL REFERENCES tally_connection_profiles(id) ON DELETE RESTRICT,
    adapter_kind TEXT NOT NULL,
    chunk_size INTEGER NOT NULL CHECK (chunk_size >= 1),
    expected_voucher_count INTEGER NOT NULL CHECK (expected_voucher_count >= 0),
    expected_debit_total TEXT NOT NULL CHECK (expected_debit_total NOT GLOB '*[^0-9.]*'),
    expected_credit_total TEXT NOT NULL CHECK (expected_credit_total NOT GLOB '*[^0-9.]*'),
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS posting_chunks (
    id TEXT PRIMARY KEY,
    posting_plan_id TEXT NOT NULL REFERENCES posting_plans(id) ON DELETE CASCADE,
    chunk_index INTEGER NOT NULL CHECK (chunk_index >= 0),
    chunk_kind TEXT NOT NULL CHECK (chunk_kind IN ('Masters', 'Vouchers')),
    item_ids_json TEXT NOT NULL,
    payload_sha256 TEXT NOT NULL,
    payload_text TEXT NOT NULL,
    status TEXT NOT NULL,
    attempt_count INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS posting_attempts (
    id TEXT PRIMARY KEY,
    chunk_id TEXT NOT NULL REFERENCES posting_chunks(id) ON DELETE CASCADE,
    attempt_number INTEGER NOT NULL CHECK (attempt_number >= 1),
    http_status INTEGER,
    transport_outcome TEXT NOT NULL,
    parsed_created INTEGER NOT NULL DEFAULT 0,
    parsed_altered INTEGER NOT NULL DEFAULT 0,
    parsed_ignored INTEGER NOT NULL DEFAULT 0,
    parsed_errors INTEGER NOT NULL DEFAULT 0,
    line_errors_json TEXT NOT NULL DEFAULT '[]',
    response_sha256 TEXT,
    started_at TEXT NOT NULL,
    finished_at TEXT
);

CREATE TABLE IF NOT EXISTS reconciliation_results (
    id TEXT PRIMARY KEY,
    batch_id TEXT NOT NULL REFERENCES batches(id) ON DELETE RESTRICT,
    chunk_id TEXT REFERENCES posting_chunks(id) ON DELETE RESTRICT,
    outcome TEXT NOT NULL,
    expected_count INTEGER NOT NULL,
    confirmed_count INTEGER NOT NULL,
    rejected_count INTEGER NOT NULL,
    ignored_or_altered_count INTEGER NOT NULL,
    details_json TEXT NOT NULL DEFAULT '{}',
    verified_by TEXT NOT NULL,
    verified_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS exported_artifacts (
    id TEXT PRIMARY KEY,
    batch_id TEXT NOT NULL REFERENCES batches(id) ON DELETE RESTRICT,
    format TEXT NOT NULL,
    scope TEXT NOT NULL,
    file_path TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    record_count INTEGER NOT NULL CHECK (record_count >= 0),
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS audit_events (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE RESTRICT,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    action TEXT NOT NULL,
    actor TEXT NOT NULL,
    summary TEXT NOT NULL,
    metadata_json TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL
);

-- Enforce append-only audit_events
CREATE TRIGGER IF NOT EXISTS trg_audit_events_no_update
BEFORE UPDATE ON audit_events
BEGIN
    SELECT RAISE(ABORT, 'audit_events is append-only and cannot be updated');
END;

CREATE TRIGGER IF NOT EXISTS trg_audit_events_no_delete
BEFORE DELETE ON audit_events
BEGIN
    SELECT RAISE(ABORT, 'audit_events is append-only and cannot be deleted');
END;

-- Indexed lookup paths for large imports and reconciliation
CREATE INDEX IF NOT EXISTS idx_source_rows_worksheet_row
    ON source_rows(worksheet_id, row_number);
CREATE INDEX IF NOT EXISTS idx_vouchers_import_job
    ON canonical_vouchers(import_job_id);
CREATE INDEX IF NOT EXISTS idx_vouchers_batch
    ON canonical_vouchers(batch_id);
CREATE INDEX IF NOT EXISTS idx_vouchers_company_type_date
    ON canonical_vouchers(company_id, voucher_type, voucher_date);
CREATE INDEX IF NOT EXISTS idx_voucher_entries_voucher
    ON voucher_entries(voucher_id, entry_index);
CREATE INDEX IF NOT EXISTS idx_validation_issues_job_sev
    ON validation_issues(import_job_id, severity, resolution_status);
CREATE INDEX IF NOT EXISTS idx_validation_issues_voucher
    ON validation_issues(voucher_id);
CREATE INDEX IF NOT EXISTS idx_batches_workspace_state
    ON batches(workspace_id, state, created_at);
CREATE INDEX IF NOT EXISTS idx_posting_chunks_plan_status
    ON posting_chunks(posting_plan_id, status);
CREATE INDEX IF NOT EXISTS idx_audit_events_workspace_time
    ON audit_events(workspace_id, created_at);
