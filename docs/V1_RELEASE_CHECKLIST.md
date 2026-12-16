# v1.0.0 Release Checklist

This checklist tracks the release work that can be proven without a live Tally environment. Live Tally validation remains an explicit `v1.0.1` follow-up and must not be represented as completed by this document.

## Required before publishing v1.0.0

- [ ] Run Rust, frontend unit, browser E2E, dependency, and package workflows on the release commit.
- [ ] Run the database migration/backup regression tests and encrypted-backup verification.
- [ ] Confirm portable mapping packages remain at `schema_version: "1.0"`; reject unrecognised versions.
- [ ] Configure and test Windows Authenticode signing, macOS Developer ID signing/notarization, and Tauri updater signatures on a release-candidate tag.
- [ ] Generate release notes, checksums, known limitations, and an SBOM for every installer release.
- [ ] Exercise the guided first-run flow with the synthetic sample workbooks.
- [ ] Triage all critical and high-severity issues; document approved mitigations.

## Deferred to v1.0.1

- [ ] Controlled live Tally.ERP 9, TallyPrime 1–6, and TallyPrime 7.x validation.
- [ ] Evidence-backed compatibility promotion in `COMPATIBILITY.md`, including the exact Tally build, company configuration, input data, import response, reconciliation result, and restart-recovery result.

## Release support package

Include the installer, `SHA256SUMS.txt`, signed updater metadata when configured, changelog/release notes, known limitations, and the generated SBOM. Support reports must contain only redacted diagnostics—never accounting records, secrets, passphrases, or raw spreadsheet cells.
