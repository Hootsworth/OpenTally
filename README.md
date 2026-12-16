# openTally

**openTally** is a local-first, open-source desktop accounting data preparation and interchange workbench for **Tally**. It lets accounting operators import Excel/CSV/ODS workbooks, map columns with versioned templates, inspect normalised records with full cell-level provenance, group rows into balanced vouchers, verify masters and accounting rules, review and approve batches, export Tally-compatible XML/JSON files or post directly to a locally configured Tally instance, and reconcile every posting attempt.

openTally is **not** a general ledger and does not replace Tally as the system of record.

## Key Guarantees

- **Local-first & private:** Runs locally on SQLite with zero mandatory cloud accounts, telemetry, or external AI calls.
- **Decimal-safe arithmetic:** Monetary values use `rust_decimal::Decimal` in Rust, canonical decimal `TEXT` in SQLite, and decimal strings across IPC — never binary floating-point (`f32`/`f64`/`REAL`/JS `number`).
- **Source provenance:** Every canonical voucher and normalized field traces back to its exact source file, worksheet, row, and cell coordinate.
- **Conservative validation & human approval:** Balanced vouchers are never assumed valid without structural, date, master, and voucher-specific checks. Fuzzy master matches and batch approvals require explicit user confirmation.
- **Safe Tally integration:** Distinguishes HTTP transport success from Tally accounting import outcomes, persists posting plans/chunks before transmission, serializes writes per company, and flags uncertain timeouts for reconciliation instead of blindly retrying.

## Repository Layout

- `apps/desktop/` — Tauri 2 desktop shell (`src-tauri/`) and React/TypeScript/Vite UI (`src/`)
- `crates/` — Modular monolith Rust crates (`common`, `core`, `ingestion`, `mapping`, `normalization`, `accounting`, `validation`, `master-data`, `grouping`, `batch`, `persistence`, `tally-adapter`, `reconciliation`)
- `adapters/` — External format & protocol adapters (`tally-xml`, `tally-json`, `file-export`)
- `fixtures/` — Synthetic spreadsheets, golden Tally XML/JSON payloads, responses, and edge-case inputs
- `tests/` — Integration, crash-recovery, security, 50k-row performance, and E2E tests
- `docs/` — Architecture, Roadmap, DoD, Design Implementation, Compatibility Matrix, Threat Model, User Guide, and Implementation Log

## Development Setup

### Prerequisites

- **Rust** (stable, `rustfmt`, `clippy`)
- **Node.js** (20+) & **npm**
- **Tauri 2 OS prerequisites** (Xcode Command Line Tools on macOS; WebView2 + MSVC Build Tools on Windows; WebKitGTK on Linux)

### Common Commands

```bash
# Run Rust checks and tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Run 50,000-row performance benchmark
cargo test --release --test perf_50k -- --nocapture

# Frontend checks & build
npm --prefix apps/desktop install
npm --prefix apps/desktop run typecheck
npm --prefix apps/desktop run lint
npm --prefix apps/desktop run test
npm --prefix apps/desktop run build

# Run desktop application in dev mode
cargo tauri dev
```

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Roadmap](docs/ROADMAP.md)
- [Definition of Done](docs/DOD.md)
- [Design Implementation](docs/design/DESIGN_IMPLEMENTATION.md)
- [Tally Compatibility Matrix](docs/COMPATIBILITY.md)
- [Threat Model & Security](docs/THREAT_MODEL.md)
- [User Guide](docs/USER_GUIDE.md)
- [Implementation Log](docs/IMPLEMENTATION_LOG.md)

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
