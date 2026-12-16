# openTally Architecture

**Status:** Proposed engineering baseline\
**Product:** openTally\
**Architecture style:** Local-first modular monolith\
**Primary platform:** Desktop\
**Integration target:** TallyPrime / compatible Tally installations\
**Licence target:** Apache-2.0, subject to dependency review

## 1. Purpose

openTally is a desktop accounting data preparation and interchange
workbench. It imports spreadsheet data, maps it into a canonical
accounting model, groups source rows into vouchers, validates the
results, manages posting batches, communicates with Tally through
supported file and direct interfaces, and reconciles import outcomes.

It is not a general ledger and does not replace Tally as the accounting
system of record.

## 2. Architectural principles

1.  **Canonical model first:** spreadsheet layouts and Tally payloads
    are adapters around a stable domain model.
2.  **Local-first:** processing and persistence happen locally by
    default.
3.  **Accounting correctness:** decimal arithmetic, explicit invariants,
    conservative validation.
4.  **Traceability:** every canonical field and voucher can be traced to
    source rows.
5.  **Human approval:** no silent master merges, financial corrections,
    or posting.
6.  **Safe integration:** transport success is distinct from import
    success.
7.  **Recoverability:** interrupted work can resume without corrupting
    committed state.
8.  **Modular monolith:** clear boundaries without distributed-system
    complexity.
9.  **Design consistency:** UI must follow the separately supplied OS
    design Markdown as its sole visual authority.
10. **Evidence-based compatibility:** support claims require tested
    Tally versions and fixtures.

## 3. System context

``` mermaid
flowchart TD
    U[Accounting operator] --> UI[openTally desktop UI]
    UI --> APP[Tauri command and event boundary]
    APP --> CORE[Rust application core]
    CORE --> DB[(SQLite)]
    CORE --> FILES[Local source and export files]
    CORE --> ING[Spreadsheet ingestion]
    CORE --> MAP[Mapping and normalisation]
    CORE --> ACC[Canonical accounting domain]
    ACC --> VAL[Validation and grouping]
    VAL --> BATCH[Batch and approval workflow]
    BATCH --> ADAPTER[Tally adapter boundary]
    ADAPTER --> XML[XML file / HTTP adapter]
    ADAPTER --> JSON[JSON adapter]
    XML --> TALLY[Tally target company]
    JSON --> TALLY
    TALLY --> REC[Response and reconciliation]
    REC --> DB
```

## 4. Technology baseline

  Layer                  Baseline
  ---------------------- ---------------------------------------------------------------
  Desktop runtime        Tauri 2
  UI                     React, TypeScript, Vite
  UI state               Zustand or equivalent
  Large tables           TanStack Table with row virtualisation
  Rust backend           Stable Rust
  Spreadsheet parsing    Calamine, subject to format tests
  CSV                    Rust CSV parser
  Financial arithmetic   `rust_decimal` or equivalent decimal type
  Dates                  Chrono or equivalent
  Persistence            SQLite with migrations
  HTTP                   Reqwest or equivalent
  Serialization          Serde plus XML serialization/parser libraries
  UI tests               Playwright
  Rust tests             Cargo test; property-based testing where useful
  CI                     Formatting, lint, typecheck, tests, dependency/licence checks

Review exact dependency licences, feature flags, maintenance status, and
platform support before adoption. Spreadsheet UI packages require
separate licence review.

## 5. Runtime boundaries

### 5.1 Frontend

Responsibilities: - Render screens and design-system components. -
Collect user input. - Display source and canonical data. - Display
validation issues and progress. - Send typed commands to the backend. -
Subscribe to progress and state events. - Never calculate accounting
truth independently.

### 5.2 Tauri IPC boundary

Responsibilities: - Expose a small set of typed commands. - Validate
command inputs. - Authorise operations against current workspace and
batch state. - Emit structured progress/state events. - Avoid arbitrary
command execution or generic filesystem access from the UI.

Example command families: - `workspace_*` - `source_file_*` -
`mapping_*` - `import_*` - `voucher_*` - `validation_*` - `grouping_*` -
`batch_*` - `tally_connection_*` - `posting_*` - `reconciliation_*` -
`backup_*`

The actual command list should be versioned and documented. Do not
expose internal Rust structs directly as an unstable public API.

### 5.3 Rust application core

Coordinates use cases and domain services. It must not become a single
unstructured service. Keep module ownership explicit.

## 6. Suggested crate boundaries

  -----------------------------------------------------------------------
  Crate                   Owns                    Must not own
  ----------------------- ----------------------- -----------------------
  `common`                IDs, shared errors,     Accounting workflows
                          safe primitives         

  `core`                  Application use cases   UI rendering
                          and orchestration       

  `ingestion`             Workbook and CSV        Tally payloads
                          reading                 

  `mapping`               Mapping schemas and     Posting
                          transformations         

  `normalization`         Typed canonical input   UI state
                          construction            

  `accounting`            Voucher domain and      Spreadsheet parsing or
                          invariants              Tally transport

  `validation`            Rules, issue model,     Silent correction
                          validation execution    

  `master-data`           Master references and   Automatic ambiguous
                          matching candidates     merges

  `grouping`              Grouping strategies and Tally transport
                          provenance              

  `batch`                 Batch lifecycle and     External protocol
                          approvals               details

  `persistence`           SQLite repositories and Domain policy hidden in
                          migrations              SQL

  `tally-adapter`         Adapter traits and      UI
                          capability model        

  `reconciliation`        Expected/actual         Blind retries
                          comparison and          
                          uncertain outcome       
                          handling                
  -----------------------------------------------------------------------

Adapters: - `tally-xml` - `tally-json` - `file-export`

The accounting crate must not depend on any Tally adapter.

## 7. Canonical domain model

The canonical model is the centre of the system.

### 7.1 Core entities

-   `Workspace`
-   `CompanyProfile`
-   `TallyConnectionProfile`
-   `SourceFile`
-   `SourceWorksheet`
-   `SourceRow`
-   `SourceCellReference`
-   `MappingTemplate`
-   `MappingTemplateVersion`
-   `ImportJob`
-   `CanonicalVoucher`
-   `VoucherEntry`
-   `LedgerReference`
-   `MasterReference`
-   `BillAllocation`
-   `CostCentreAllocation`
-   `TaxDetail`
-   `InventoryLine`
-   `ValidationRule`
-   `ValidationIssue`
-   `IssueResolution`
-   `Batch`
-   `BatchItem`
-   `Approval`
-   `PostingAttempt`
-   `PostingChunk`
-   `ReconciliationResult`
-   `AuditEvent`

### 7.2 Voucher model requirements

A voucher needs, as applicable: - Stable internal ID. - Target company
identity. - Voucher type. - Voucher number and reference. - Voucher
date. - Narration. - Party ledger. - Ledger entries. - Debit/credit
direction. - Currency. - Bill allocations. - Cost-centre allocations. -
Tax/GST details. - Inventory lines. - Source provenance. - Validation
state. - Posting state.

Use typed voucher-specific structures or carefully constrained optional
sections. Avoid one untyped map of arbitrary fields.

### 7.3 Financial precision

Never use binary floating-point for monetary amounts.

Choose and document one persistence strategy: - Canonical decimal
strings with validated scale; or - Integer minor units plus explicit
currency precision, where that model is sufficient.

The domain layer should use a decimal type. Define rounding policy,
precision, and currency handling. Do not silently round values to make a
voucher balance.

## 8. Import pipeline

``` mermaid
flowchart TD
    A[Select file] --> B[Inspect workbook]
    B --> C[Select worksheet]
    C --> D[Parse source rows]
    D --> E[Apply mapping version]
    E --> F[Normalise typed records]
    F --> G[Preserve source provenance]
    G --> H[Group rows into vouchers]
    H --> I[Run validation]
    I --> J{Blocking issues?}
    J -- Yes --> K[Review and resolve]
    K --> I
    J -- No --> L[Create reviewable batch]
    L --> M[User approval]
    M --> N[Export or post]
    N --> O[Reconcile]
```

Every stage must be persisted sufficiently to recover after
interruption. Persist stage transitions and checkpoints. A failed parse
must not produce a partially valid batch without clearly marking it
incomplete.

### 8.1 Ingestion

Handle: - XLSX, XLS, CSV, and ODS when tested. - Multiple worksheets. -
Header rows and headerless data. - Formula cells without executing
formulas. - Date serials and text dates. - Locale-specific decimal and
date formats. - Blank and malformed rows. - Merged cells and unsupported
workbook features.

Report every excluded or unsupported record with a source reference.

### 8.2 Mapping

Mapping templates are versioned. A mapping describes: - Source worksheet
selection. - Header row or fixed column positions. - Source-to-target
field mapping. - Constants and defaults. - Transformation functions from
a safe, constrained set. - Grouping keys. - Date/number locale. -
Voucher type rules. - Required-field policy.

Do not execute arbitrary user-provided code as a transformation.

### 8.3 Grouping

Supported strategies: - Exact key. - Composite key. - Sequential
grouping. - Rule-based grouping. - Manual group, split, and merge.

Persist the strategy, key values, source rows, and user edits. Grouping
must be reversible before posting.

## 9. Validation architecture

A validation rule should be pure where possible and return structured
issues.

Issue fields: - `id` - `code` - `severity` - `message` - `rule_id` -
`rule_version` - `voucher_id` - `source_row` - `field_path` -
`suggested_action` - `resolution_status`

Categories: - Structural. - Date and period. - Accounting balance. -
Master existence and matching. - Duplicate. - Voucher-specific. -
Tax/GST. - Bill-wise. - Cost-centre. - Inventory. - Target Tally
compatibility.

Validation must distinguish errors from warnings and informational
findings. A user cannot approve a batch with unresolved blocking errors.
Warning overrides require explicit acknowledgement and an audit event.

## 10. Master-data model

Master types should be extensible: - Ledger. - Group. - Voucher type. -
Cost centre/category. - Stock group. - Stock item. - Unit of measure. -
Godown/location. - Tax-related master where applicable.

Support: - Existing-master snapshots where retrieval is available. -
User-provided master lists. - Exact matching. - Advisory fuzzy
matching. - Missing-master reporting. - Proposed master creation with
explicit parent/group. - Master dependency ordering.

Do not assume that every Tally installation exposes every master query
identically. Capability-test each operation.

## 11. Batch lifecycle

Suggested state machine:

``` mermaid
stateDiagram-v2
    [*] --> Draft
    Draft --> Processing
    Processing --> NeedsReview
    Processing --> Failed
    NeedsReview --> Ready
    NeedsReview --> Draft
    Ready --> Approved
    Approved --> Exported
    Approved --> Posting
    Posting --> PartiallyPosted
    Posting --> OutcomeUncertain
    Posting --> Posted
    PartiallyPosted --> Posting
    OutcomeUncertain --> ReconciliationRequired
    ReconciliationRequired --> Posted
    ReconciliationRequired --> PartiallyPosted
    ReconciliationRequired --> Failed
    Exported --> [*]
    Posted --> [*]
```

State transitions must be validated in the backend. The UI must not be
able to force a batch into `Approved` or `Posted`.

## 12. Tally adapter architecture

Define a protocol-independent adapter interface with operations such
as: - `probe_capabilities` - `test_connection` - `select_company` or
verify active company where supported - `fetch_masters` where
supported - `prepare_payload` - `export_payload` - `submit_payload` -
`parse_response` - `verify_import`

Keep XML and JSON implementations separate.

### 12.1 Compatibility

Maintain `docs/COMPATIBILITY.md` with: - Tally product and release. -
Operating system. - Interface type. - Supported operations. - Payload
fixture version. - Tested company configuration. - Known limitations. -
Test date and test status.

Use official Tally documentation and live test instances to verify
schemas. Do not infer JSON support on older releases or assume every
feature is supported by every adapter.

### 12.2 Direct posting

-   Default to localhost.
-   Require explicit configuration for LAN targets.
-   Validate host and port.
-   Use connection timeouts.
-   Do not log full accounting payloads by default.
-   Persist a posting plan before transmission.
-   Use bounded chunks.
-   Serialize writes to the same company.
-   Parse accounting-level response details.
-   Mark uncertain outcomes.
-   Reconcile before retrying uncertain chunks.
-   Retry only known-safe failures.
-   Preserve payload hashes and attempt metadata.

Exactly-once posting must not be claimed without a verified idempotency
facility from the target. Use stable source references and post-import
reconciliation as safeguards.

### 12.3 File export

Support: - XML export. - JSON export where supported. - Separate master
and voucher export. - Selected voucher export. - Batch export. - Output
preview and validation. - Retention of exact generated payload and hash.

## 13. Reconciliation

Reconciliation compares: - Expected vouchers and counts. - Submitted
chunk and payload identity. - Tally response counts and error details. -
Imported vouchers where retrieval/reporting is supported. - Source
references and target references where available.

Result states: - Confirmed imported. - Confirmed rejected. - Partially
imported. - Ignored or altered, with explicit interpretation. - Outcome
uncertain. - Manual verification required.

Never equate HTTP 200 with successful import. Never retry an uncertain
operation blindly.

## 14. Persistence

SQLite requirements: - Foreign keys enabled. - Migrations. - WAL mode
where appropriate. - Indexed lookup paths. - Transactions for state
transitions. - Decimal-safe amount storage. - Audit history. - Backup
and restore. - Crash-recovery tests.

Use repository interfaces. Do not let frontend screens issue arbitrary
SQL or embed database policy.

## 15. Security and privacy

Threat model includes: - Malicious or malformed workbooks. - Formula
injection in exported CSV. - Path traversal. - XML external entity
attacks. - Unsafe XML parsing. - Untrusted Tally endpoints. - Local data
exposure. - Log leakage. - Dependency compromise. - Accidental duplicate
posting. - Application crash during posting.

Controls: - Treat all imported content as untrusted. - Never execute
spreadsheet formulas or cell content. - Disable external entity
resolution. - Validate generated XML and JSON. - Restrict Tally endpoint
configuration. - Avoid arbitrary shell access. - Minimise sensitive
logs. - Secure backups. - Dependency and licence scanning. - Explicit
user confirmation before posting.

## 16. Performance

Target benchmarks on a documented baseline desktop: - Parse 50,000
supported rows: under 10 seconds. - Normalise 50,000 rows: under 10
seconds. - Baseline validation: under 15 seconds. - Smooth virtualised
table display. - No blocking UI operations.

These are targets, not guarantees. Benchmark representative workbook
complexity and record hardware/software conditions.

Use bounded worker pools, backpressure, cancellation, progress events,
checkpoints, and profiling.

## 17. Observability

Provide local diagnostics: - Structured logs. - Import job IDs. - Batch
IDs. - Posting attempt IDs. - Timings by pipeline stage. - Counts by
validation severity. - Sanitised integration diagnostics.

Never log full financial data by default. Provide an explicit diagnostic
export with sensitive-data warnings and redaction.

## 18. Testing strategy

-   Unit tests: domain, decimal, mapping, grouping, validation.
-   Property tests: balancing, grouping, state transitions.
-   Golden tests: XML/JSON payloads and Tally responses.
-   Integration tests: database, import pipeline, batch lifecycle.
-   End-to-end tests: desktop workflow.
-   Performance tests: large workbooks and virtualised tables.
-   Recovery tests: interruption and uncertain posting.
-   Live Tally tests: controlled company and recorded exact release.

Mocks are useful for deterministic tests but do not establish real Tally
compatibility.

## 19. Deployment

Build signed/reproducible desktop packages for supported operating
systems. Initial priority may be Windows, followed by macOS, but the
codebase should not hardcode platform assumptions.

Provide: - Versioned migrations. - Backup before schema migration. -
Safe update behaviour. - Release notes. - Checksums/signatures where
feasible. - Rollback or recovery instructions. - Clear
supported-platform matrix.

## 20. Explicit non-goals

For initial releases: - Do not become a general ledger. - Do not replace
Tally. - Do not add mandatory cloud accounts. - Do not upload accounting
files to AI services. - Do not build microservices. - Do not silently
alter accounting data. - Do not claim universal Tally compatibility. -
Do not implement every inventory, payroll, banking, or tax workflow
before the core import pipeline is reliable.
