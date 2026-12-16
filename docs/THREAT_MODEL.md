# openTally Threat Model & Security Controls

## 1. Scope & Assets

openTally runs locally on an accounting operator's workstation. Critical local assets include:
- Local SQLite workspace database (company profiles, vouchers, party ledgers, amounts, batch history, immutable audit trail).
- Imported spreadsheet files (XLSX, XLS, CSV, ODS) from external/untrusted sources.
- Generated Tally XML/JSON/CSV export artifacts and SQLite backups.
- Local or explicit-LAN Tally HTTP connection endpoints.

## 2. Threat Matrix & Implemented Controls

| Threat | Vector | Implemented Control |
| :--- | :--- | :--- |
| **Malicious spreadsheet formulas / macros** | Crafted XLSX/XLS/ODS cells containing formulas (`=CMD(...)`, macros) | `calamine` reads cached values only; formulas are never evaluated or executed. Formula text is quarantined as diagnostic metadata only. |
| **CSV Formula Injection** | Exported CSV cells beginning with `=`, `+`, `-`, `@`, `\t`, `\r` executed when opened in Excel | `adapters/file-export` neutralizes formula-leading characters in exported CSV cells by prefixing `'`. |
| **XML External Entity (XXE) & XML Bomb** | Malicious Tally responses or XML files with `<!DOCTYPE>` / `<!ENTITY>` | `quick-xml` parser does not resolve external entities or DTDs; explicit rejection of `<!DOCTYPE` / `<!ENTITY` declarations in parser boundary. |
| **Path Traversal** | Malcrafted file paths (`../../etc/passwd`, null bytes, symlink escapes) in IPC commands | Backend canonicalizes and validates all file paths, rejects null bytes/non-regular files, and constrains Tauri capabilities without arbitrary shell/FS wildcards. |
| **Untrusted Tally Endpoints (SSRF / Data Exfiltration)** | Operator or tampered config pointing Tally adapter at external internet hosts or arbitrary URLs | `EndpointConfig` defaults strictly to `127.0.0.1:9000`, validates `http`/`https` schemes with no embedded credentials/paths, and blocks non-loopback hosts unless `allow_lan = true` and `lan_warning_acknowledged = true`. |
| **Accidental Duplicate Posting** | Network timeout, Tally crash, or operator double-clicking Retry after an unknown outcome | `PostingPlan` + `PostingChunk`s + payload SHA-256 hashes persist before transmission. Per-company `Mutex` serializes writes. Timeouts/ambiguous replies move chunks to `OutcomeUncertain → ReconciliationRequired` and block retry until reconciled. |
| **Crash During Import or Posting** | Power loss or process kill mid-batch | SQLite WAL mode + transactional state checkpoints. Startup recovery detects `InFlight` chunks and flags them `OutcomeUncertain` rather than assuming failure or success. |
| **Sensitive Data in Logs** | Party names, voucher numbers, amounts, or XML payloads printed to `stdout`/log files | `common::Redacted<T>` masks sensitive financial fields in default `tracing` logs; only IDs, counts, timings, and sanitized error codes are logged by default. |
| **Audit History Tampering** | Accidental or malicious deletion/update of `audit_events` | SQLite `BEFORE UPDATE` and `BEFORE DELETE` triggers raise `ABORT` on `audit_events`; reversals create new offsetting vouchers rather than deleting batches. |
| **Unencrypted Backup Exposure** | Plaintext SQLite backups copied to shared folders | Backups include SHA-256 verification manifests and explicit user warnings in the UI and User Guide advising OS-level disk encryption (FileVault/BitLocker) and restricted folder permissions. |
| **Dependency / Supply-Chain Risk** | Vulnerable or copyleft-incompatible crates/npm packages | `deny.toml` (`cargo-deny`) enforces Apache-2.0-compatible licenses and blocks wildcard/git dependencies in CI. |
