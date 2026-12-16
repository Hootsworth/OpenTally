# Security Policy

## Local-First Security Posture

openTally processes sensitive accounting workbooks locally on the user's workstation. It does not require cloud connectivity, telemetry, or external AI services.

See [docs/THREAT_MODEL.md](docs/THREAT_MODEL.md) for the full threat model covering untrusted workbooks, XXE prevention, CSV formula-injection neutralization, Tally endpoint confinement, SQLite backups, and log redaction.

## Reporting a Vulnerability

Please **do not** open public GitHub issues for suspected security vulnerabilities (including XML/CSV injection, path traversal, accidental data leakage, or unsafe dependency advisories).

Instead, report vulnerabilities privately to the repository maintainers via GitHub Security Advisories on `https://github.com/Hootsworth/OpenTally/security/advisories` with:

- Steps to reproduce or a minimal synthetic fixture
- Affected crate/module and version/commit
- Impact assessment

Maintainers will acknowledge receipt, triage severity prior to release, and coordinate a patched release with credit if desired.
