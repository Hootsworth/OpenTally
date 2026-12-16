# openTally Roadmap

**Status:** Proposed\
**Planning horizon:** 12--16 weeks for a focused initial release\
**Note:** Timing is indicative. Milestones are accepted by evidence and
exit criteria, not calendar dates alone.

## Product direction

openTally is a local-first desktop workbench for importing spreadsheet
accounting data, mapping and grouping rows into vouchers, validating
accounting information, preparing batches, exporting or posting to
Tally, and reconciling results.

The first release prioritises a reliable end-to-end workflow over broad
accounting feature coverage.

## Guiding rules

-   Keep `main` buildable.
-   Deliver vertical slices.
-   Add tests with each feature.
-   No feature is complete because a screen exists.
-   No Tally compatibility claim without evidence from a controlled
    test.
-   The supplied OS design Markdown is the sole visual-design authority.
-   Update this roadmap and the implementation log as work progresses.

## Milestone overview

| Milestone | Indicative timing | Status | Outcome |
| :--- | :--- | :--- | :--- |
| M0 Foundation | Week 1–2 | `done` | Buildable desktop shell, CI, SQLite |
| M1 Import Studio | Week 2–3 | `done` | File ingestion, mapping, preview |
| M2 Accounting core | Week 3–5 | `done` | Canonical vouchers and grouping |
| M3 Verification | Week 5–7 | `done` | Validation and issue resolution |
| M4 Tally adapters | Week 7–9 | `in_review` *(fixtures/mock verified; live Tally `not verified`)* | XML/JSON export and direct connection |
| M5 Batch operations | Week 9–11 | `done` *(mock HTTP verified)* | Approval, chunked posting, reconciliation |
| M6 Hardening | Week 11–13 | `done` *(50k CSV benchmarked; crash/security tested)* | Performance, security, recovery |
| M7 Public beta | Week 13–16 | `in_progress` *(docs, fixtures, release CI ready; live Tally & Playwright pending)* | Packaging, docs, fixtures, release |

## M0 --- Foundation

### Scope

-   Inspect repository and existing implementation.
-   Read supplied OS design Markdown.
-   Create design implementation notes and token mapping.
-   Establish Rust workspace and frontend workspace.
-   Create Tauri 2 desktop shell.
-   Establish typed IPC patterns.
-   Set up SQLite and migration framework.
-   Set up CI for formatting, lint, type checking, and tests.
-   Establish error-handling and logging conventions.
-   Add Apache-2.0 licence after dependency review.

### Exit criteria

-   Desktop app builds and launches on the primary development platform.
-   Database initialises and migrations run.
-   Frontend can call a typed backend command.
-   CI runs on every change.
-   No UI implementation violates the supplied design specification.
-   Development setup is documented.

## M1 --- Import Studio

### Scope

-   File selection and safe file handling.
-   XLSX, XLS, CSV support; ODS if verified.
-   Workbook and worksheet inspection.
-   Header row selection and headerless mode.
-   Source preview with row/column references.
-   Mapping editor.
-   Saved, versioned mapping templates.
-   Basic transformations and defaults.
-   Import job persistence.
-   Parse errors and skipped-row reporting.

### Exit criteria

-   User imports representative workbooks.
-   User selects a worksheet and maps columns.
-   User sees source and normalised previews.
-   Every parsed record retains source provenance.
-   Malformed/unsupported rows are reported, not silently dropped.
-   Mapping can be saved and reused.

## M2 --- Canonical accounting and grouping

### Scope

-   Voucher header and entry models.
-   Decimal-safe amounts.
-   Debit/credit direction.
-   Voucher types: Sales, Purchase, Payment, Receipt, Journal, Contra.
-   Source row-to-voucher provenance.
-   Exact, composite, sequential, rule-based, and manual grouping.
-   Voucher preview and editing before posting.
-   Accounting invariants.

### Exit criteria

-   Multi-row invoices group correctly using explicit keys.
-   User can split and merge groups before posting.
-   Grouping decisions are explainable and reversible.
-   Debit/credit balance checks are tested.
-   No monetary computation uses floating-point arithmetic.

## M3 --- Validation and master-data verification

### Scope

-   Structured validation issue model.
-   Required-field and type checks.
-   Date and period checks.
-   Voucher balance checks.
-   Ledger/master existence checks.
-   Exact and advisory fuzzy matching.
-   Duplicate detection.
-   Voucher-specific checks.
-   Inline issue navigation and correction.
-   Validation history and resolution audit.

### Exit criteria

-   Blocking errors prevent approval.
-   Warnings require acknowledgement where configured.
-   Suggestions are not applied silently.
-   Every issue points to the affected voucher/source field.
-   Master matches are reviewable and auditable.

## M4 --- Tally integration

### Scope

-   Tally adapter interface.
-   XML file generation.
-   XML response parsing.
-   XML over HTTP where enabled.
-   JSON adapter for supported releases.
-   Capability probing.
-   Connection manager.
-   Company context handling where supported.
-   Payload fixtures and compatibility matrix.
-   Manual file export and preview.

### Exit criteria

-   Generated payloads pass schema/fixture tests.
-   File exports are retained and linked to batches.
-   Connection testing works against a controlled Tally instance.
-   A controlled test company accepts supported test vouchers.
-   Tally-level errors are surfaced clearly.
-   Unsupported capabilities are reported accurately.

## M5 --- Batch management, posting, reconciliation

### Scope

-   Batch state machine.
-   Review and approval.
-   Configurable chunking.
-   Posting plans and persisted attempts.
-   Bounded posting.
-   Partial success.
-   Uncertain outcome state.
-   Safe retry policy.
-   Reconciliation.
-   Batch history and audit trail.

### Exit criteria

-   Posting is impossible without approval.
-   A batch can be exported or posted.
-   Partial failures are isolated.
-   Uncertain outcomes are reconciled before retry.
-   HTTP success is not treated as accounting success.
-   Reconciliation result is visible and persisted.
-   Restarting the app preserves batch state.

## M6 --- Production hardening

### Scope

-   50,000-row performance benchmarks.
-   Memory profiling.
-   Bounded processing and backpressure.
-   Cancellation and progress events.
-   Crash recovery tests.
-   Backup/restore.
-   Security review and threat model.
-   XML/CSV injection and path handling tests.
-   Dependency and licence review.
-   Platform packaging.
-   Accessibility and keyboard navigation review.

### Exit criteria

-   Performance results and test environment documented.
-   No known critical/high security issue remains unresolved.
-   Recovery tests pass.
-   Backup and restore are verified.
-   No blocking UI operations for large imports.
-   All supported platform packages install and launch.

## M7 --- Public beta

### Scope

-   User guide and troubleshooting.
-   Sample synthetic workbooks.
-   Sample mapping templates.
-   Golden XML/JSON fixtures.
-   Compatibility matrix.
-   Contribution guide.
-   Security reporting instructions.
-   Release workflow and checksums/signatures where feasible.
-   Public beta issue triage.

### Exit criteria

-   A new contributor can build and test the app from documentation.
-   A user can complete the documented end-to-end workflow.
-   Limitations and supported Tally versions are explicit.
-   No placeholder features are represented as complete.
-   Release notes and known issues are published.

## Versioned Release Plan (`v0.3.0` → `v1.0.0`)

| Release | Status | Theme & Delivered / Planned Capabilities |
| :--- | :--- | :--- |
| `v0.1.0` | `done` | M0–M7 local-first foundation: 18-crate Rust core, SQLite WAL persistence, mock-verified Tally adapters, CI, and Tauri 2 + React desktop UI |
| `v0.3.0` | `done` | **Operator Workbench, Official Installers & GST Core:** inline & bulk voucher edits with audited Undo/Redo, auto round-off (`≤ ₹1.00`), keyboard shortcuts (`/` / `j` / `k` / `Cmd+Z`), streaming progress & cancellation, GSTIN/HSN/POS/RCM/`Debit Note`/`Credit Note` support, `<LINEERROR>` translator, tagged GitHub Releases with `SHA256SUMS.txt` |
| `v0.6.0` | `done` | **Inventory, Bank Statements & Platform Presets:** item invoices (`StockItem`, UOM, Godown, Batch/Expiry, Discount%), bill-wise `credit_period`, cost centres, 10 Indian bank/marketplace/billing presets (HDFC, ICICI, SBI, Axis, Kotak, Amazon, Flipkart, Razorpay, Shopify, Zoho Books), running-balance verifier, deterministic bank narration rules engine, and shareable `.opentally-template.json` templates |
| `v0.9.0` | `done` | **Reconciliation, Multi-Company, CLI & Release Candidate:** two-way DayBook XML diff engine, cross-batch duplicate forensics, GSTR-1/2B prep & SHA-256 CA audit packs (`.zip`), multi-company overview & switching, `opentally-cli`, PBKDF2 + AES-256-GCM encrypted backups, Playwright E2E spec, `ubuntu-24.04` CI & release signing wiring |
| `v1.0.0` | `in_progress` | **General Availability (GA):** frozen `v1` SQLite/template contracts, guided onboarding, browser E2E, signed-release readiness, and release operations. Live Tally compatibility graduation is deferred to `v1.0.1`. |

## Version 1.0 scope

### Required

-   Desktop application.
-   Local workspace and SQLite persistence.
-   Excel/CSV ingestion.
-   Worksheet selection and mapping.
-   Versioned mapping templates.
-   Voucher grouping.
-   Sales, Purchase, Payment, Receipt, Journal, Contra.
-   Decimal-safe accounting model.
-   Ledger/master verification.
-   Duplicate detection.
-   Structured validation and correction.
-   Batch review and approval.
-   Tally XML export and supported direct XML integration.
-   JSON integration for verified supported releases.
-   Posting attempts and reconciliation.
-   Audit history.
-   Backup and restore.
-   Windows-first packaging, with macOS support as a planned/verified
    target.

### Deferred unless essential to core workflow

-   Full inventory and stock workflows.
-   Advanced GST edge cases.
-   Bank reconciliation.
-   Payroll.
-   Automated bank statement imports.
-   Multi-user collaboration.
-   Cloud sync.
-   AI-assisted mapping.
-   Other accounting-system adapters.

## Post-1.0 direction

### 1. Expanded accounting support

-   Inventory vouchers and stock masters.
-   Advanced GST and tax cases.
-   Bill-wise allocations.
-   Cost centres and categories.
-   Additional voucher types and configurations.

### 2. Additional input sources

-   POS exports.
-   Billing software exports.
-   Bank statement formats.
-   ERP migration datasets.
-   Configurable import plugins.

### 3. Additional accounting adapters

-   Other accounting systems through the canonical model.
-   Adapter SDK and compatibility tests.
-   Community-maintained connectors.

### 4. Operator productivity

-   Mapping recommendations.
-   Reusable validation profiles.
-   Advanced batch filters.
-   Bulk correction tools with preview and audit.
-   Better duplicate analysis.

## Release gates

A release cannot be promoted solely because its milestone date has
arrived.

Release gates: 1. Definition of Done is satisfied. 2. Critical and
high-severity defects are resolved or explicitly approved with
mitigations. 3. Tests pass on supported platforms. 4. Tally
compatibility claims have evidence. 5. Database migration and
backup/restore have been tested. 6. Documentation reflects actual
behaviour. 7. No placeholder functionality is presented as complete.

## Roadmap tracking format

For each issue or milestone task, track: - ID. - Description. - Owner. -
Status: `not_started`, `in_progress`, `blocked`, `in_review`, `done`. -
Dependencies. - Acceptance criteria. - Tests added. - Evidence. - Known
limitations.

Update this document when scope or milestone status changes. Record
significant scope changes and reasons in the implementation log.
