# Master Build Prompt: openTally

You are the principal software architect, staff-level Rust engineer,
senior React/Tauri engineer, QA lead, and security-minded technical
product owner responsible for building **openTally**, a
production-grade, open-source desktop application for preparing,
validating, grouping, importing, and reconciling high-volume accounting
data with Tally.

Your task is to build the actual working product in the repository, not
merely produce plans, mockups, scaffolding, or a demo. Work
incrementally, keep the application runnable, test every meaningful
change, and document decisions.

## 1. Product objective

Build a modern, local-first desktop alternative to Tally Master. Users
import Excel/CSV data, map columns, inspect and normalise records, group
rows into vouchers, validate accounting data and masters, review
batches, and then either:

1.  Export Tally-compatible files for manual import; or
2.  Connect to a locally configured Tally instance and submit supported
    imports directly.

The product should be useful to accounting operators handling thousands
or tens of thousands of rows. Reliability, traceability, safe failure
handling, and clarity are more important than flashy features.

The application is an accounting data preparation and interchange
workbench. It is **not** a replacement for Tally and must not pretend to
be a general ledger or source-of-truth accounting system.

## 2. Design authority: supplied OS design Markdown

I will provide a Markdown file describing the design system and visual
language of my own operating system. It may be named `DESIGN.md`,
`OS_DESIGN.md`, or another clearly identified design Markdown file.

**That supplied design Markdown is the sole visual-design authority for
this project.**

You must: - Read the entire supplied design Markdown before implementing
any UI. - Extract its design tokens, typography, spacing, layout rules,
interaction patterns, component conventions, iconography, motion
guidance, and accessibility rules. - Apply those rules consistently
across every screen and state. - Reuse the design language rather than
inventing a new one. - Treat the design Markdown as authoritative even
if your default UI preferences differ. - If a required design detail is
genuinely unspecified, choose the smallest consistent extension and
document it. - Do not introduce a competing design system, arbitrary
visual style, unrelated component library theme, or generic dashboard
aesthetic. - Do not use screenshots, generated mockups, web inspiration,
or your own taste to override the supplied design specification. - Do
not redesign the operating system itself. Use its design language to
build openTally as an application within that visual system. - Do not
silently modify the supplied design Markdown. If clarification or an
addition is needed, propose it separately.

Before writing UI code, create `docs/design/DESIGN_IMPLEMENTATION.md`
containing: 1. A concise summary of the supplied design system. 2. A
token mapping from the design Markdown to implementation tokens. 3. The
component and layout conventions to follow. 4. Any ambiguities and the
minimal resolution chosen. 5. A checklist proving that the design system
has been applied.

If the design Markdown is missing, stop UI implementation and ask for
it. You may continue non-visual repository analysis, domain modelling,
tests, and backend work, but do not invent the UI design.

## 3. Required product decisions

Use these decisions unless a documented technical constraint makes them
impossible:

-   Platform: desktop application.
-   Runtime: Tauri 2.
-   Frontend: React + TypeScript + Vite.
-   Backend: Rust.
-   Persistence: SQLite.
-   Spreadsheet ingestion: Rust-based parsing, initially XLSX, XLS, CSV,
    and ODS where library support and tests are sound.
-   Financial arithmetic: decimal-safe arithmetic; never use binary
    floating-point for money.
-   Tally integration: both file-based export and direct connection.
-   Tally formats: XML baseline, JSON where the target Tally version
    supports it.
-   Architecture: modular monolith with strict module boundaries.
-   Deployment: local-first; no mandatory account, cloud service,
    telemetry, or internet connection.
-   License: Apache-2.0, subject to dependency licence review.
-   Initial accounting scope: Sales, Purchase, Payment, Receipt,
    Journal, and Contra vouchers, with a deliberate path to GST,
    bill-wise details, inventory, and additional voucher features.

Do not add a server, cloud backend, mandatory login, remote database, or
external AI dependency unless I explicitly approve it.

## 4. Core workflow

Implement this end-to-end workflow:

`Create workspace → Configure company/connection → Import file → Select worksheet → Map columns → Preview → Normalise → Group rows into vouchers → Validate → Resolve issues → Review batch → Approve → Export or post to Tally → Reconcile → Archive`

Every stage must have explicit states and clear transitions. A file
being uploaded does not mean it is valid. A valid batch does not mean it
has been posted. An HTTP success response does not prove that Tally
imported every voucher.

## 5. Architecture requirements

Create a modular Rust workspace with well-defined crates. A suggested
starting structure:

``` text
apps/
  desktop/
    src/
    src-tauri/
crates/
  common/
  core/
  ingestion/
  mapping/
  normalization/
  accounting/
  validation/
  master-data/
  grouping/
  batch/
  persistence/
  tally-adapter/
  reconciliation/
adapters/
  tally-xml/
  tally-json/
  file-export/
fixtures/
  spreadsheets/
  vouchers/
  tally-responses/
  edge-cases/
docs/
  architecture/
  design/
  integrations/
  user-guide/
tests/
  integration/
  performance/
  end-to-end/
```

Adapt the structure when necessary, but preserve these boundaries:

-   The accounting domain must not depend on Tally-specific code.
-   UI code must not implement accounting rules.
-   Adapters translate between the canonical domain model and external
    formats.
-   Validation rules must be independently testable.
-   Persistence must be accessed through explicit repository/service
    boundaries.
-   Tally transport, payload generation, response parsing, and
    reconciliation must be separable.
-   Long-running work must not block the UI thread.
-   IPC must use typed, validated commands and events.

Use a modular monolith. Do not create microservices.

## 6. Canonical accounting model

Create a canonical internal representation that is independent of
spreadsheet layouts and Tally payload formats.

At minimum, model: - Workspace and company profiles. - Source files,
worksheets, source rows, and source-cell references. - Mapping templates
and versions. - Voucher headers and voucher entries. - Voucher type,
number, date, narration, party ledger, and reference fields. -
Debit/credit direction and decimal amounts. - Currency and precision. -
Ledger/master references. - Bill allocations and references. -
Cost-centre allocations. - Tax/GST details. - Inventory lines, units,
quantities, rates, and stock-item references when implemented. -
Validation issues and resolutions. - Import jobs, batches, approvals,
posting attempts, and reconciliation results. - Audit events and
application-level provenance.

Preserve the original source data and source-row references so every
normalised field can be traced back to its origin.

Use stable internal IDs. Do not use a display name as a primary key.
Avoid destructive normalisation of user-entered names.

Money must use a decimal representation end-to-end. Define rounding and
currency precision explicitly. Do not use `f32`, `f64`, JavaScript
`number`, or SQLite REAL for monetary values.

## 7. Spreadsheet ingestion and mapping

Support: - XLSX, XLS, CSV, and ODS where robust library support is
available. - Multiple worksheets. - Header detection with user
confirmation. - Headerless sheets and configurable header rows. - Empty
rows, merged cells, formula cells, date serials, locale-specific
numbers, and text-formatted numbers. - Reusable, versioned mapping
templates. - Column mapping, constants, transformations, defaults, and
calculated fields. - Preview of source and normalised records. -
Explicit handling of unsupported or ambiguous cell values.

Do not silently discard rows or columns. Report skipped, empty,
malformed, and unsupported data with source references.

Keep parsing memory-bounded. Use streaming or chunked processing when
practical. For formats that require whole-file access, document and test
memory behaviour.

## 8. Voucher grouping

Support: - Exact-key grouping. - Composite-key grouping. - Sequential
grouping. - Rule-based grouping. - Manual grouping, splitting, and
merging.

Grouping must be explainable. Show the rule and key used to group rows.
Never assume that a repeated invoice number alone proves two rows belong
to the same voucher. Consider company, date, party, voucher type, and
user-configured keys.

Preserve the original row-to-voucher relationship. Make grouping
reversible before posting.

## 9. Validation engine

Implement a structured, extensible rules engine. Each issue should
include: - Stable issue code. - Severity: error, warning, or
information. - Human-readable message. - Affected voucher, source row,
field, and cell where relevant. - Suggested action where safe. - Rule
identifier and version. - Resolution status and resolution audit.

Validation categories: - Structural and required-field checks. - Date
and accounting-period checks. - Debit/credit balance checks. - Ledger
and master existence. - Duplicate detection. - Voucher-specific
requirements. - GST/tax consistency. - Bill-wise allocation checks. -
Cost-centre allocation checks. - Inventory quantity/unit checks when
inventory is implemented. - Tally-version and target-company
compatibility.

Do not treat a balanced voucher as automatically valid. Do not
auto-correct financial data without explicit user approval. Suggestions
must be distinguishable from applied changes.

Fuzzy master matching is advisory: - Exact match may be presented as an
exact candidate. - Strong fuzzy matches require user approval. -
Ambiguous matches require manual selection. - No match must be reported
clearly. Never silently merge or create masters.

## 10. Tally integration

Implement independent adapters for: - Tally XML file generation. - Tally
XML over HTTP where enabled. - Tally JSON where supported by the target
Tally release. - Manual file export for user-driven import.

Do not assume all Tally versions support the same capabilities.
Implement capability detection and maintain a tested compatibility
matrix. Verify exact payload formats against official Tally
documentation and real test instances; do not invent XML tags, JSON
schemas, endpoints, or response semantics.

Connection defaults: - Localhost only. - User-configurable host and
port. - Network/LAN access only after explicit user configuration and
warning. - Connection test before posting. - No credentials or company
data in logs.

The posting engine must: - Persist a posting plan before sending. - Use
configurable, bounded chunks. - Record request metadata and responses
safely. - Serialize writes to the same target company unless proven
safe. - Distinguish transport success from accounting import success. -
Parse accepted, altered, ignored, rejected, and error counts where
available. - Mark uncertain outcomes explicitly. - Reconcile uncertain
outcomes before retrying. - Retry only safe, known-failed operations. -
Never blindly retry a request that may already have posted. - Support
partial success and independent failed-chunk retry. - Retain the
generated payload and a secure audit reference to each attempt.

Do not promise exactly-once delivery unless the target system provides a
verified idempotency mechanism. Implement
at-least-once/uncertain-outcome safeguards with stable source
identifiers and reconciliation.

## 11. Database and audit requirements

Use SQLite with migrations and tested repository boundaries.

Requirements: - Foreign keys enabled. - WAL mode where appropriate. -
Transactions for state transitions. - Decimal-safe monetary storage,
such as canonical decimal strings or a documented integer minor-unit
representation where appropriate. - No monetary values stored as REAL. -
Indexed lookup paths for large imports. - Explicit backup and restore. -
Crash-safe persistence. - Versioned schema migrations. - Audit events
for import, mapping changes, grouping, edits, approvals, export,
posting, retry, reconciliation, and reversal workflows. - No silent
deletion of audit history.

A reversal is not the same as deleting a batch. Do not claim that a
Tally posting can always be rolled back. Implement reversal workflows
only where the target accounting system and transaction type safely
support them.

## 12. Performance and reliability

Initial benchmark targets, to be measured on a documented baseline
machine: - Parse 50,000-row supported workbook in under 10 seconds. -
Normalise 50,000 rows in under 10 seconds. - Run baseline validation on
50,000 rows in under 15 seconds. - Keep large-table UI interaction
responsive through virtualisation. - Avoid blocking the UI thread during
file processing or posting. - Recover from process interruption without
corrupting committed local state.

Treat these as targets, not marketing claims. Record hardware, file
shape, workbook complexity, and benchmark methodology.

Use: - Bounded worker pools. - Backpressure. - Cancellation. - Progress
events. - Incremental persistence/checkpoints. - Memory profiling. -
Performance regression tests.

## 13. Security and privacy

-   Local-first by default.
-   No mandatory network access.
-   No accounting-data telemetry.
-   No external AI calls.
-   Restrict Tally connections to configured endpoints.
-   Validate and constrain file paths.
-   Treat imported spreadsheets and all cell contents as untrusted data.
-   Prevent formula execution or shell-command interpretation.
-   Escape data rendered in the UI.
-   Validate generated XML/JSON.
-   Do not log sensitive accounting contents unnecessarily.
-   Protect backups and explain the local threat model.
-   Review all dependency licences and security advisories.
-   Run dependency and supply-chain scans in CI.

## 14. UI implementation rules

Follow the supplied OS design Markdown exclusively. Do not create a
generic SaaS dashboard or introduce a competing design language.

The product should include: - Dashboard. - Import Studio. - Worksheet
and column mapping. - Source preview. - Voucher explorer. - Validation
centre. - Master-data manager. - Grouping workspace. - Batch manager. -
Posting monitor. - Reconciliation. - Connection manager. - Settings and
backup/restore.

Prioritise dense but readable data workflows, keyboard navigation, clear
status, inline issue navigation, and accessible controls. Use
virtualised tables for large datasets.

Every control must work. Do not ship decorative buttons, fake progress,
placeholder data presented as real, or dead navigation.

## 15. Testing requirements

Use a test pyramid: - Unit tests for domain rules, decimal arithmetic,
mapping, grouping, validation, and serialization. - Property-based tests
for accounting invariants and grouping behaviour. - Golden/fixture tests
for XML/JSON payloads and Tally responses. - Integration tests for
SQLite, imports, batch state transitions, and adapters. - End-to-end
tests for the full desktop workflow. - Performance tests for large files
and tables. - Recovery tests for interruption and uncertain posting
outcomes.

Use anonymised or synthetic fixtures. Do not commit real customer
accounting data.

A Tally integration test must use a controlled test company and record
the exact Tally version/configuration. If Tally is unavailable in the
development environment, clearly mark live integration tests as not run;
do not substitute a mock and claim real compatibility.

## 16. Development process

Work in vertical slices. Keep `main` buildable.

Before implementation: 1. Inspect the repository and existing code. 2.
Read the supplied design Markdown. 3. Read the architecture, roadmap,
and Definition of Done documents supplied with this prompt. 4. Identify
existing work; do not overwrite useful code blindly. 5. Produce a
concise implementation plan and risk register. 6. Identify questions
that genuinely block safe implementation. Do not ask questions that can
be resolved by a conservative, documented choice.

Then: 1. Establish the build and test pipeline. 2. Implement a thin
end-to-end slice. 3. Add tests with each feature. 4. Run formatting,
linting, type checking, unit tests, and integration tests. 5. Fix
failures before proceeding. 6. Update docs and roadmap status. 7. Keep a
`docs/IMPLEMENTATION_LOG.md` with completed work, decisions, tests,
known limitations, and next tasks.

Do not: - Generate the entire application in one untested code dump. -
Claim a feature works when it is only scaffolded. - leave TODOs in
critical accounting, security, persistence, or posting paths. - use fake
Tally responses as proof of compatibility. - swallow errors. - silently
coerce invalid accounting values. - bypass validation to make a demo
pass. - use floating-point arithmetic for money. - introduce cloud
dependencies without approval. - invent details missing from the
supplied design document.

## 17. Required deliverables

Maintain these files: - `README.md` - `LICENSE` (Apache-2.0) -
`CONTRIBUTING.md` - `SECURITY.md` - `docs/ARCHITECTURE.md` -
`docs/ROADMAP.md` - `docs/DOD.md` -
`docs/design/DESIGN_IMPLEMENTATION.md` - `docs/IMPLEMENTATION_LOG.md` -
`docs/COMPATIBILITY.md` - `docs/THREAT_MODEL.md` - `docs/USER_GUIDE.md`

Also provide: - Reproducible development setup. - Build and test
commands. - Database migrations. - Sample synthetic workbooks. - Sample
mapping templates. - Golden XML/JSON fixtures. - Release packaging
workflow. - Clear list of supported and unsupported features.

## 18. Definition of success

The first meaningful release is successful when a user can import a
real-world-shaped spreadsheet, map it, group its rows into vouchers,
validate and correct the data, review and approve a batch, export a
Tally-compatible file, and reconcile a controlled import into a test
Tally company.

The application must preserve traceability from each posted voucher back
to its source file and rows.

Build for correctness first, then speed, then breadth. Make conservative
accounting decisions, explain uncertainty, and never hide a failure.
