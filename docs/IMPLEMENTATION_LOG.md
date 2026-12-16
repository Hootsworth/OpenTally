# openTally Implementation Log

This log records completed milestones, key engineering decisions, verification evidence, known limitations, and next tasks.

---

## Entry 1 — Project Initiation & Design Authority (2026-12-16)

- **Repository Setup:** Initialized Git repository connected to `https://github.com/Hootsworth/OpenTally.git` (remote verified empty at setup time).
- **Design System Installed:** Installed `DESIGN.md` via `npx getdesign@latest add dribbble` and authored [docs/design/DESIGN_IMPLEMENTATION.md](design/DESIGN_IMPLEMENTATION.md) before writing any UI code.
- **Tally Research:** Verified official TallyPrime XML envelope structure (`<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA>...`), `<ISDEEMEDPOSITIVE>` + negative/positive `<AMOUNT>` rules, `<IMPORTRESULT>` / `<RESPONSE>` parsing (`CREATED`, `ALTERED`, `IGNORED`, `ERRORS`, `LINEERROR`), TDL `Export` queries for `Company` and `Ledger`, and confirmed native JSON support starting in TallyPrime Release 7.0.

---

## Entry 2 — M0–M7 Core Implementation, Desktop UI & Verification (2026-12-16)

- **Implemented Crates & Adapters (Modular Monolith):**
  - `crates/common`: Typed UUIDv7 identifiers, `rust_decimal`-backed `Money` & `CurrencyCode` (zero `f32`/`f64`), `AppError`, and `Redacted<T>` log wrapper.
  - `crates/persistence`: SQLite (`WAL` mode, `PRAGMA foreign_keys = ON`, `0001_initial.sql` with strictly `TEXT` monetary columns, append-only `audit_events` triggers, hot backup & SHA-256 verification/restore). Fixed a non-reentrant `Mutex` deadlock in `ImportRepository::list_interrupted_import_jobs` and `BatchPostingRepository::list_batches` caught by crash-recovery tests.
  - `crates/ingestion`, `crates/mapping`, `crates/normalization`: Safe path/magic-byte validation, chunked XLSX/XLS/CSV/ODS parsing (formulas never evaluated), locale-aware date/number parsing, immutable versioned mapping templates with constrained pure transforms, and cell-level provenance.
  - `crates/accounting`, `crates/grouping`: Pure canonical voucher model (Sales, Purchase, Payment, Receipt, Journal, Contra) + `ExactKey`, `CompositeKey`, `Sequential`, `RuleBased`, and `Manual` (split/merge/revert) strategies with `proptest` invariants.
  - `crates/master-data`, `crates/validation`: Advisory Jaro-Winkler fuzzy matching (requires explicit user approval), topological master dependency sorting, and pure 11-category validation engine.
  - `crates/tally-adapter`, `adapters/tally-xml`, `adapters/tally-json`, `adapters/file-export`: Localhost-default `EndpointConfig` with explicit LAN opt-in, XXE-immune `quick-xml` parser (catching truncated XML via EOF unclosed-tag check, UTF-8 & UTF-16 BOM), per-company write serialization, capability-gated TallyPrime 7.0+ JSON adapter, and formula-injection-safe CSV/XML/JSON export.
  - `crates/batch`, `crates/reconciliation`, `crates/core` (`opentally-core`): Backend-enforced batch state machine, pre-send `PostingPlan` + bounded chunk persistence, safe retry gate blocking blind retries of `OutcomeUncertain`, explicit reversing-voucher workflow, and startup crash recovery.
  - `apps/desktop/`: Tauri 2 shell (`src-tauri/`) with 36 typed IPC commands + React/TypeScript/Vite frontend (`src/`) implementing all 13 screens strictly per `DESIGN.md` and `docs/design/DESIGN_IMPLEMENTATION.md` with `@fontsource-variable/mona-sans` and `@tanstack/react-virtual`.
- **50,000-Row Performance Benchmark (`--release`):**
  - **Machine:** Apple M5, 16 GiB RAM, macOS 27.2.1 (`aarch64`), `rustc 1.96.0`
  - **Dataset:** 50,000 synthetic CSV rows (25,000 2-entry vouchers across Sales, Purchase, Receipt, Payment, Journal, Contra)
  - **Results:** Parse `0.046s` (target `<10.0s`), Normalise `0.056s` (target `<10.0s`), Group + Baseline Validation `0.452s` (target `<15.0s`).
- **Known Limitations:**
  - Live TallyPrime / Tally.ERP 9 integration is **`not verified`** in this macOS environment (no running Tally server attached; HTTP XML tests ran against a local loopback mock server).
  - Playwright E2E spec (`tests/end-to-end/workbench.spec.ts`) is authored; live Chromium Playwright execution was not run in this environment (Vitest + Testing Library exercised all 13 tabs).
  - `cargo-deny` binary was not installed locally (`deny.toml` and CI job configured).
- **Next Tasks:**
  - Validate live Tally integration tests against controlled TallyPrime 7.x and Tally.ERP 9 6.x instances when Tally access is available.

---

## Entry 3 — Release `v0.3.0`: Operator Workbench, Official Installers & GST Core (2026-12-16)

- **GST & Statutory Accounting (`accounting`, `mapping`, `normalization`, `grouping`, `validation`, `tally-xml`):**
  - Added Indian GSTIN Mod-36 checksum & state-code validation (`gst_state_name`, `validate_gstin`), `RoundOffConfig` + `apply_voucher_round_off`, and `DebitNote` / `CreditNote` variants on `VoucherType`.
  - Extended `TaxDetail`, `TargetField`, normalization, grouping extraction, validation rules (GSTIN checksum, HSN/SAC 4/6/8-digit check, Place of Supply vs. GSTIN state warning, Debit/Credit Note original invoice check), and Tally XML serialization (`PARTYGSTIN`, `PLACEOFSUPPLY`, `ISREVERSECHARGEAPPLICABLE`, `ORIGINALINVOICENUMBER`, `ORIGINALINVOICEDATE`, `HSNCODE`).
  - Added `adapters/tally-xml/src/error_translator.rs` to translate raw Tally `<LINEERROR>` messages into actionable categories and suggested fixes.
- **Operator Workbench & Progress Cancellation (`apps/desktop/`):**
  - Added backend-managed lossless Undo/Redo stacks, inline voucher editing (`voucher_update_inline`), bulk edits & auto round-off (`voucher_bulk_edit`), bulk warning acknowledgement (`validation_bulk_acknowledge_warnings`), Tauri `opentally://progress` streaming events, and active operation cancellation (`operation_cancel`).
  - Added React UI controls in Voucher Explorer (checkbox selection, bulk toolbar, inline inspector editor, GST badges), Validation Centre (`Acknowledge All Open Warnings`, `Auto Round-Off Unbalanced`), AppShell progress bar with `Cancel`, and keyboard shortcuts (`/` search focus, `j`/`k` row navigation, `Cmd/Ctrl+Z` / `Cmd/Ctrl+Shift+Z` undo/redo).
- **Release & Site (`site/`, `.github/workflows/release.yml`, `fixtures/`):**
  - Bumped workspace & desktop package version to `0.3.0`, added `SHA256SUMS.txt` publishing to `release.yml`, and added synthetic GST sample CSV `fixtures/spreadsheets/sample_gst_invoices.csv`.

---

## Entry 4 — Release `v0.6.0`: Inventory, Bank Statements & Platform Presets (2026-12-16)

- **Inventory & Allocations (`accounting`, `mapping`, `normalization`, `grouping`, `validation`, `tally-xml`):**
  - Extended `InventoryLine` with `discount_percent`, `batch_name`, `mfg_date`, `expiry_date`, and `ledger_name` plus `BillCreditPeriod` and `RunningBalance` target fields.
  - Added inventory discount range validation (`0..=100%`), discounted `qty × rate` line verification, manufacturing/expiry chronology checks, and `MasterKind::StockItem` catalog existence warnings.
  - Updated Tally XML serialization to emit `<BILLCREDITPERIOD>`, `<ISINVOICE>Yes</ISINVOICE>`, and full `<ALLINVENTORYENTRIES.LIST>` blocks with `<BATCHALLOCATIONS.LIST>` and `<ACCOUNTINGALLOCATIONS.LIST>`.
- **Bank Statement Engine & Platform Presets (`crates/mapping/src/bank.rs`, `crates/mapping/src/presets.rs`):**
  - Added exact decimal running-balance drift verification (`verify_bank_running_balances`) and deterministic priority/direction-filtered narration classification rules (`evaluate_narration_rules` with Contains/StartsWith/safe Regex).
  - Added 10 curated built-in presets (HDFC, ICICI, SBI, Axis, Kotak, Amazon India, Flipkart, Razorpay, Shopify, Zoho Books) with header alias scoring (`match_presets_against_headers`) and `.opentally-template.json` portable package import/export (`schema_version = "1.0"`).
- **Desktop IPC, UI & Fixtures (`apps/desktop/`, `fixtures/`):**
  - Added Tauri commands (`presets_list`, `template_export_portable`, `template_import_portable`, `bank_apply_narration_rules`, `bank_verify_running_balance`), extended Mapping Studio with Preset Picker + portable template import/export + running-balance checker, and added Bank Narration Rules + Inventory/Bill/Cost-Centre views to Voucher Explorer.
  - Added `fixtures/spreadsheets/sample_bank_hdfc.csv` and `fixtures/spreadsheets/sample_inventory_invoice.csv`.

## Entry 5 — `v0.9.0` (Reconciliation, Multi-Company, CLI & Release Candidate)

- **Two-Way Diff & Cross-Batch Forensics (`tally-xml`, `reconciliation`, `persistence`):**
  - Added `parse_daybook_vouchers_xml` in `adapters/tally-xml/src/parser.rs` (UTF-8/UTF-16 BOM aware, XXE-hardened) and `compute_two_way_diff` in `crates/reconciliation/src/diff.rs` (`Matched`, `AmountMismatch`, `DateMismatch`, `PartyMismatch`, `MissingInTally`, `ExtraInTally`).
  - Added `analyze_cross_batch_duplicates` in `crates/reconciliation/src/duplicates.rs` (`ExactVoucherNumber`, `CompositeDatePartyAmount`, `FuzzyNearDuplicate`) plus `list_company_vouchers_for_forensics` and `list_company_summaries` in `crates/persistence`.
- **GST Prep & CA Audit Pack (`file-export`):**
  - Added `build_gstr1_report` (B2B, B2C, CDNR, HSN summary + formula-safe HSN CSV) and `reconcile_gstr2b_csv` in `adapters/file-export/src/gst_reports.rs`.
  - Added `export_ca_audit_pack` in `adapters/file-export/src/audit_pack.rs` bundling Tally XML, formula-safe CSV register, GSTR-1 JSON & HSN CSV, reconciliation history, audit trail, and `manifest.json` SHA-256 hashes inside a deflated `.zip`.
- **Encrypted SQLite Backups (`persistence`):**
  - Added `BackupService::create_encrypted_backup`, `verify_encrypted_backup`, and `verify_and_restore_encrypted` using `ring` (`PBKDF2-HMAC-SHA256` + `AES-256-GCM`).
- **Headless CLI & Desktop UI (`apps/cli`, `apps/desktop`):**
  - Added `apps/cli` (`opentally` binary) with `presets`, `inspect`, `validate`, `export`, `diff`, and `backup create/verify` commands + `cli_e2e` integration test.
  - Added 8 Tauri IPC commands, Multi-Company Overview, Two-Way DayBook Diff & Duplicate Forensics UI, CA Audit Pack & GSTR-1/2B Prep controls, Encrypted Backup passphrases, Playwright config/spec, and `docs/RELEASE_SIGNING.md`.
- **CI & Landing Page:**
  - Updated CI & Release workflows to `ubuntu-24.04` (fixing Ubuntu 26.04 apt 403 errors) and adjusted `perf_50k` debug vs. release thresholds.
  - Updated `site/index.html` to `v0.9.0` preserving the updated `change.html` UI/UX.
