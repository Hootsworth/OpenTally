# Contributing to openTally

Thank you for helping build openTally! Please review [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [docs/DOD.md](docs/DOD.md) before making changes.

## Architectural & Quality Rules

1. **Preserve crate boundaries:** `crates/accounting` must never depend on Tally adapters, ingestion, or SQLite. UI code must never compute accounting truth or issue arbitrary SQL.
2. **No floating-point money:** Never use `f32`, `f64`, JavaScript `number`, or SQLite `REAL` for monetary values.
3. **Traceability & no silent mutation:** Retain source-row/cell references and never silently coerce invalid values or merge fuzzy master matches without explicit user confirmation.
4. **Design authority:** All UI changes must strictly follow [DESIGN.md](DESIGN.md) and [docs/design/DESIGN_IMPLEMENTATION.md](docs/design/DESIGN_IMPLEMENTATION.md).
5. **Synthetic fixtures only:** Never commit real client/company accounting data. All test fixtures must be synthetic or fully anonymized.
6. **Honest Tally claims:** Never mark a Tally release or capability as live-verified based on mocks alone; record live test evidence in [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md).

## Pull Request Checklist

- `cargo fmt --all -- --check` passes.
- `cargo clippy --workspace --all-targets -- -D warnings` passes.
- `cargo test --workspace` passes with new unit/integration tests for your change.
- `npm --prefix apps/desktop run typecheck && npm --prefix apps/desktop run lint && npm --prefix apps/desktop run test` passes for UI changes.
- [docs/IMPLEMENTATION_LOG.md](docs/IMPLEMENTATION_LOG.md) is updated for milestone or architectural changes.
