# openTally User Guide

## Overview

openTally prepares, normalises, groups, validates, exports, and reconciles spreadsheet accounting data for Tally without replacing Tally as your general ledger.

## End-to-End Workflow

1. **Create Workspace & Company Profile:** Open openTally, create a local workspace, and enter the exact Tally Company Name (`SVCURRENTCOMPANY`) and currency settings.
2. **Import Workbook:** Select an `.xlsx`, `.xls`, `.csv`, or `.ods` file in **Import Studio**. Inspect sheets, confirm the header row (or choose Headerless mode), and review the ingestion report for blank, merged, formula, or malformed cells.
3. **Map Columns:** Map source columns to canonical voucher fields (Date, Voucher Type, Voucher Number, Party Ledger, Ledger Name, Debit/Credit/Amount, Narration, Reference, Cost Centre, Bill Ref, GST fields). Apply safe transformations and save a reusable versioned mapping template.
4. **Preview & Group:** Inspect side-by-side Source vs Normalised previews, choose a grouping strategy (`ExactKey`, `CompositeKey`, `Sequential`, `RuleBased`, or `Manual`), and inspect/split/merge voucher groups with full source-row traceability.
5. **Validate & Resolve Masters:** Run the validation engine. Review blocking errors, resolve missing or fuzzy-matched ledgers explicitly in **Master-Data Manager**, and acknowledge any configured warnings.
6. **Review & Approve Batch:** Create a batch, verify totals and voucher counts, and record explicit approval.
7. **Export or Post to Tally:**
   - **Manual Export:** Generate Tally-compatible XML (or JSON on verified TallyPrime 7.0+ targets) and import manually in Tally (`Alt + O`).
   - **Direct Posting:** Test localhost (`127.0.0.1:9000`) connection in **Connection Manager**, then post bounded chunks in **Posting Monitor**.
8. **Reconcile & Archive:** Verify created/altered/ignored/error counts in **Reconciliation**. Any interrupted or uncertain chunk must be reconciled before retrying.

## Backups & Privacy

- All data lives locally in SQLite (WAL mode). Use **Settings & Backup/Restore** to create verified SHA-256 checksummed backups before major upgrades or imports.
- Store database backups in encrypted, access-controlled locations (e.g., FileVault/BitLocker-protected volumes).
