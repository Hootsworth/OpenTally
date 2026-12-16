# openTally Definition of Done

This document defines the minimum acceptance bar for features,
milestones, and releases. It is intended to prevent incomplete UI,
unsafe accounting behaviour, and unverified integration claims from
being treated as finished work.

## 1. General feature Definition of Done

A feature is done only when all applicable conditions are met:

-   [ ] Requirements and expected behaviour are documented.
-   [ ] The implementation follows the architecture boundaries.
-   [ ] UI follows the supplied OS design Markdown exclusively.
-   [ ] All controls and actions work; no decorative dead controls.
-   [ ] Loading, empty, success, error, and cancellation states are
    handled.
-   [ ] Inputs are validated at the backend boundary.
-   [ ] Errors are actionable and do not silently disappear.
-   [ ] Relevant unit and integration tests exist.
-   [ ] Formatting, linting, type checking, and relevant tests pass.
-   [ ] Accessibility and keyboard behaviour are considered.
-   [ ] Documentation and implementation log are updated.
-   [ ] No placeholder data is presented as real data.
-   [ ] Known limitations are stated.

## 2. Accounting correctness

-   [ ] Monetary values use decimal-safe types end-to-end.
-   [ ] No money is stored or calculated using binary floating-point.
-   [ ] Currency precision and rounding policy are documented.
-   [ ] Debit and credit directions are explicit.
-   [ ] Voucher balance rules are tested.
-   [ ] Voucher-specific requirements are tested.
-   [ ] Date and period rules are explicit.
-   [ ] Missing masters are identified.
-   [ ] Fuzzy matching is advisory and requires approval.
-   [ ] No financial value is silently corrected or rounded.
-   [ ] Every normalised voucher retains source provenance.
-   [ ] Every manual correction is auditable.
-   [ ] Balanced vouchers are not assumed to be valid without other
    checks.

## 3. Import and mapping

-   [ ] Supported file types are documented.
-   [ ] File type and content are validated.
-   [ ] Multiple worksheets are handled.
-   [ ] Header and headerless modes are supported as claimed.
-   [ ] Date and number locale handling is tested.
-   [ ] Formula cells are not executed.
-   [ ] Empty, malformed, and unsupported rows are reported.
-   [ ] Source row and cell references are preserved.
-   [ ] Mapping templates can be saved and reused.
-   [ ] Mapping templates are versioned.
-   [ ] Mapping changes do not silently alter previous import jobs.
-   [ ] Transformations are constrained and safe.
-   [ ] Large files do not cause unbounded memory growth.
-   [ ] Cancellation leaves the job in a recoverable state.

## 4. Grouping

-   [ ] Grouping strategy is visible and explainable.
-   [ ] Exact and composite keys are tested.
-   [ ] Sequential grouping is tested where supported.
-   [ ] Rule-based grouping is tested.
-   [ ] Manual split and merge are supported where claimed.
-   [ ] Source row relationships are preserved.
-   [ ] Repeated invoice numbers alone do not cause unsafe grouping.
-   [ ] Grouping is reversible before posting.
-   [ ] Grouping changes are recorded in audit history.

## 5. Validation

-   [ ] Every issue has a stable code and severity.
-   [ ] Issues identify affected voucher, row, and field where possible.
-   [ ] Blocking errors prevent approval.
-   [ ] Warning overrides require acknowledgement where configured.
-   [ ] Suggested actions are distinct from applied changes.
-   [ ] Issue resolution is audited.
-   [ ] Validation can be rerun after corrections.
-   [ ] Rules are independently testable.
-   [ ] Validation does not mutate source data.
-   [ ] Validation results are reproducible for the same inputs and rule
    versions.

## 6. Batch and approval workflow

-   [ ] Batch states are enforced by backend logic.
-   [ ] Invalid state transitions are rejected.
-   [ ] Posting requires explicit approval.
-   [ ] Approval records actor/context where available and timestamp.
-   [ ] A batch cannot be represented as posted before reconciliation
    criteria are met.
-   [ ] Partial success is represented explicitly.
-   [ ] Failed items remain inspectable.
-   [ ] Batch history is retained.
-   [ ] Reversal is not represented as deletion.
-   [ ] A batch can be exported without posting.

## 7. Tally integration

-   [ ] XML payloads are tested against fixtures and a controlled Tally
    environment.
-   [ ] JSON payloads are tested only for verified supported Tally
    releases.
-   [ ] Exact Tally release and configuration are recorded for live
    tests.
-   [ ] Capability detection is implemented where applicable.
-   [ ] Connection defaults to localhost.
-   [ ] LAN connections require explicit configuration.
-   [ ] Connection timeouts are configured.
-   [ ] Company context is verified where supported.
-   [ ] Master dependencies are handled before dependent vouchers.
-   [ ] Generated payloads are retained or reproducibly referenced.
-   [ ] Transport success is distinct from accounting import success.
-   [ ] Tally response details are parsed.
-   [ ] Accepted, altered, ignored, and rejected outcomes are
    represented where available.
-   [ ] Posting chunks are bounded and persisted.
-   [ ] Writes to one target company are serialised unless safe
    concurrency is proven.
-   [ ] Uncertain outcomes are reconciled before retry.
-   [ ] Retry does not blindly duplicate a possibly successful import.
-   [ ] Partial failures can be retried independently.
-   [ ] Unsupported Tally operations are reported honestly.
-   [ ] Mocks are not presented as proof of live compatibility.

## 8. Reconciliation

-   [ ] Expected batch totals and counts are recorded before posting.
-   [ ] Posting attempts and chunk identities are persisted.
-   [ ] Response counts are compared with expected counts where
    possible.
-   [ ] Imported records are verified using available Tally
    reports/queries where practical.
-   [ ] Uncertain results are explicitly marked.
-   [ ] Manual verification is supported when automated verification is
    unavailable.
-   [ ] Reconciliation results are immutable audit events or versioned
    records.
-   [ ] A batch is not marked fully posted based only on HTTP status.

## 9. Persistence and recovery

-   [ ] Database migrations are tested.
-   [ ] Foreign keys are enabled.
-   [ ] Monetary values are not stored as SQLite REAL.
-   [ ] Transactions protect important state transitions.
-   [ ] Crash recovery is tested at import and posting stages.
-   [ ] Backups can be created.
-   [ ] Backups can be restored and verified.
-   [ ] Schema upgrades preserve user data.
-   [ ] Audit history is not silently deleted.
-   [ ] File retention behaviour is documented.
-   [ ] Missing or moved source files are handled clearly.

## 10. Security and privacy

-   [ ] Imported files are treated as untrusted.
-   [ ] No spreadsheet formulas or cell contents are executed.
-   [ ] File paths are constrained and validated.
-   [ ] XML parsing disables unsafe external entity behaviour.
-   [ ] Generated XML/JSON is validated.
-   [ ] CSV exports are protected against formula injection where
    applicable.
-   [ ] Tally endpoints are validated and constrained.
-   [ ] No arbitrary shell execution is exposed.
-   [ ] Sensitive accounting content is not logged by default.
-   [ ] No mandatory cloud service or external AI call exists.
-   [ ] Backup privacy and local threat model are documented.
-   [ ] Dependencies are reviewed for known vulnerabilities.
-   [ ] Dependency licences are compatible with project licensing.
-   [ ] Security issues are triaged before release.

## 11. Performance and usability

-   [ ] Large tables are virtualised.
-   [ ] Heavy processing does not block the UI thread.
-   [ ] Processing uses bounded concurrency.
-   [ ] Backpressure is implemented where needed.
-   [ ] Progress is based on real work, not fake timers.
-   [ ] Cancellation is safe.
-   [ ] Performance tests use documented representative files.
-   [ ] Baseline machine and test conditions are recorded.
-   [ ] Memory use is measured for large imports.
-   [ ] Keyboard navigation and accessibility are reviewed.
-   [ ] Error navigation takes users to the relevant source/voucher
    field where possible.

## 12. Minimum V1 acceptance workflow

A release candidate must pass this complete scenario:

1.  Launch the desktop application and create a local workspace.
2.  Configure a target company profile.
3.  Import a representative Excel workbook.
4.  Select a worksheet and identify the header row.
5.  Map source columns to voucher fields.
6.  Save the mapping template.
7.  Preview source and canonical records.
8.  Group multiple source rows into vouchers.
9.  Inspect and correct grouping.
10. Run validation.
11. Identify and resolve missing masters and blocking errors.
12. Verify debit/credit balance and voucher-specific constraints.
13. Create a batch and review its contents.
14. Approve the batch.
15. Export a Tally-compatible file.
16. Connect to a controlled Tally test company.
17. Post a controlled batch through a supported direct adapter.
18. Parse Tally's response.
19. Reconcile expected and actual results.
20. Restart the application and confirm that batch history, audit trail,
    and reconciliation remain intact.

If live Tally is unavailable in the test environment, steps 16--19 must
be marked **not verified**. Mock tests may still pass, but the release
cannot claim live Tally compatibility on that evidence alone.

## 13. Initial performance acceptance targets

Targets must be benchmarked on a documented baseline desktop:

  Operation                                                        Target
  ------------------------------------ ----------------------------------
  Parse 50,000 supported rows                            Under 10 seconds
  Normalise 50,000 rows                                  Under 10 seconds
  Baseline validation of 50,000 rows                     Under 15 seconds
  Large-table display                    Responsive virtualised scrolling

Record: - CPU and memory. - OS and version. - Application build. -
Workbook size and format. - Number of sheets and populated rows. -
Formula/merged-cell complexity. - Whether timings include disk I/O. -
Repeated-run methodology.

Targets are not guarantees until measured and published.

## 14. Release Definition of Done

A public release requires:

-   [ ] All V1 required workflows are implemented.
-   [ ] No known unresolved critical defect.
-   [ ] High-severity defects are resolved or have explicit approved
    mitigations.
-   [ ] Unit, integration, and end-to-end tests pass.
-   [ ] Performance results are documented.
-   [ ] Supported platform matrix is accurate.
-   [ ] Tally compatibility matrix is evidence-based.
-   [ ] Database migration and backup/restore are tested.
-   [ ] Security and dependency review is complete.
-   [ ] User guide and troubleshooting docs are complete.
-   [ ] Sample workbooks contain synthetic data only.
-   [ ] Release notes list changes and known limitations.
-   [ ] Build artifacts are reproducible to the documented extent.
-   [ ] Licence and third-party notices are included.
-   [ ] No fake, stubbed, or placeholder feature is represented as
    complete.

## 15. Completion reporting format

For every milestone, report:

1.  **Implemented:** exact features completed.
2.  **Not implemented:** remaining scope.
3.  **Tests:** commands run and pass/fail results.
4.  **Integration evidence:** exact Tally release and environment, or
    explicitly not verified.
5.  **Performance:** benchmark results and machine details.
6.  **Security:** checks performed and outstanding issues.
7.  **Known limitations:** concise and specific.
8.  **Next milestone:** tasks and dependencies.

A task is not done because code was generated. It is done when the
acceptance criteria are met and evidence is recorded.
