import React, { useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { Archive, Check, Download, FileCheck2, RefreshCw, Send, ShieldAlert, ShieldCheck } from "lucide-react";
import { api, isTauriRuntime } from "../api/tauri";
import { useWorkbench } from "../store/workbench";

export const BatchManagerScreen: React.FC = () => {
  const {
    batches,
    activeBatchId,
    selectBatch,
    approveBatch,
    exportBatch,
    exportAuditPack,
    generateGstr1Report,
    reconcileGstr2b,
    lastExport,
    lastAuditPack,
    gstr1Report,
    gstr2bReport,
    setScreen,
    busy,
  } = useWorkbench();

  const activeBatch = batches.find((b) => b.id === activeBatchId) ?? batches[0] ?? null;
  const [approver, setApprover] = useState("operator");
  const [ackWarnings, setAckWarnings] = useState(false);
  const [notes, setNotes] = useState("");
  const [exportPath, setExportPath] = useState("");
  const [exportFormat, setExportFormat] = useState<"TallyXml" | "TallyJson" | "AuditCsv">("TallyXml");
  const [exportScope, setExportScope] = useState<"FullBatch" | "VouchersOnly" | "MastersOnly">("FullBatch");
  const [auditZipPath, setAuditZipPath] = useState("");
  const [gstr2bCsvPath, setGstr2bCsvPath] = useState("");

  const handleBrowseSave = async () => {
    if (isTauriRuntime()) {
      const ext = exportFormat === "TallyJson" ? "json" : exportFormat === "AuditCsv" ? "csv" : "xml";
      const picked = await save({ filters: [{ name: exportFormat, extensions: [ext] }] });
      if (typeof picked === "string") setExportPath(picked);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-lg)" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h1 style={{ margin: 0, fontSize: 24, fontWeight: 700 }}>Batch Manager</h1>
          <p style={{ margin: "4px 0 0", color: "var(--color-ink-muted)" }}>
            Backend-enforced approval lifecycle. Export or post only after explicit human approval.
          </p>
        </div>
        {activeBatch && (
          <span className="badge badge-plum" style={{ fontSize: 11, height: 24 }}>
            {activeBatch.state}
          </span>
        )}
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "minmax(280px, 1fr) minmax(380px, 1.5fr)", gap: "var(--space-lg)" }}>
        <div className="card-surface" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <h2 style={{ margin: "0 0 8px", fontSize: 16, fontWeight: 700 }}>Batches</h2>
          {batches.length === 0 ? (
            <div style={{ color: "var(--color-ink-muted)", fontSize: 13 }}>No batches created yet.</div>
          ) : (
            batches.map((b) => (
              <button
                key={b.id}
                type="button"
                onClick={() => void selectBatch(b.id)}
                style={{
                  textAlign: "left",
                  padding: 12,
                  borderRadius: "var(--radius-md)",
                  border: `1px solid ${b.id === activeBatch?.id ? "var(--color-primary)" : "var(--color-hairline)"}`,
                  background: b.id === activeBatch?.id ? "var(--color-surface-tab)" : "var(--color-canvas)",
                  cursor: "pointer",
                }}
              >
                <div style={{ display: "flex", justifyContent: "space-between", fontWeight: 700 }}>
                  <span>{b.name}</span>
                  <span className="badge badge-neutral">{b.state}</span>
                </div>
                <div className="tabular-nums" style={{ fontSize: 12, color: "var(--color-ink-muted)", marginTop: 4 }}>
                  {b.total_vouchers} vouchers · Dr {b.currency} {b.total_debit}
                </div>
              </button>
            ))
          )}
        </div>

        {activeBatch && (
          <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-md)" }}>
            <form
              className="card-surface"
              onSubmit={(e) => {
                e.preventDefault();
                void approveBatch(activeBatch.id, ackWarnings, approver, notes);
              }}
              style={{ display: "flex", flexDirection: "column", gap: 10 }}
            >
              <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>Approval Gate</h2>
              <div className="tabular-nums" style={{ fontSize: 13 }}>
                Vouchers: <strong>{activeBatch.total_vouchers}</strong> · Debit:{" "}
                <strong>{activeBatch.currency} {activeBatch.total_debit}</strong> · Credit:{" "}
                <strong>{activeBatch.currency} {activeBatch.total_credit}</strong>
              </div>
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
                <input
                  className="field-input"
                  value={approver}
                  onChange={(e) => setApprover(e.target.value)}
                  placeholder="Approver name"
                  aria-label="Approver name"
                />
                <input
                  className="field-input"
                  value={notes}
                  onChange={(e) => setNotes(e.target.value)}
                  placeholder="Approval notes"
                  aria-label="Approval notes"
                />
              </div>
              <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12 }}>
                <input
                  type="checkbox"
                  checked={ackWarnings}
                  onChange={(e) => setAckWarnings(e.target.checked)}
                />
                Acknowledge any open validation warnings (audited)
              </label>
              <div style={{ display: "flex", gap: 10 }}>
                <button
                  type="submit"
                  className="btn-primary"
                  disabled={busy || activeBatch.state !== "Ready"}
                >
                  <Check size={14} /> Approve Batch
                </button>
                <button
                  type="button"
                  className="btn-continue"
                  disabled={activeBatch.state !== "Approved" && activeBatch.state !== "PartiallyPosted"}
                  onClick={() => setScreen("posting")}
                >
                  <Send size={14} /> Go to Posting Monitor
                </button>
              </div>
            </form>

            <form
              className="card-surface"
              onSubmit={(e) => {
                e.preventDefault();
                if (exportPath.trim()) {
                  void exportBatch(activeBatch.id, exportPath.trim(), exportFormat, exportScope);
                }
              }}
              style={{ display: "flex", flexDirection: "column", gap: 10 }}
            >
              <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>Manual File Export</h2>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <select
                  className="select-dropdown"
                  value={exportFormat}
                  onChange={(e) => setExportFormat(e.target.value as "TallyXml" | "TallyJson" | "AuditCsv")}
                  aria-label="Export format"
                >
                  <option value="TallyXml">Tally XML</option>
                  <option value="TallyJson">Tally JSON (7.0+)</option>
                  <option value="AuditCsv">Formula-Safe Audit CSV</option>
                </select>
                <select
                  className="select-dropdown"
                  value={exportScope}
                  onChange={(e) => setExportScope(e.target.value as "FullBatch" | "VouchersOnly" | "MastersOnly")}
                  aria-label="Export scope"
                >
                  <option value="FullBatch">Full Batch</option>
                  <option value="VouchersOnly">Vouchers Only</option>
                  <option value="MastersOnly">Masters Only</option>
                </select>
                {isTauriRuntime() && (
                  <button type="button" className="btn-outline-sm" onClick={() => void handleBrowseSave()}>
                    Choose Destination…
                  </button>
                )}
              </div>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  className="field-input"
                  style={{ flex: 1 }}
                  value={exportPath}
                  onChange={(e) => setExportPath(e.target.value)}
                  placeholder="/path/to/export_batch.xml"
                  aria-label="Export file path"
                />
                <button
                  type="submit"
                  className="btn-continue"
                  disabled={busy || !exportPath.trim() || !["Approved", "Exported"].includes(activeBatch.state)}
                >
                  <Download size={14} /> Export File
                </button>
              </div>
              {lastExport && (
                <div className="card-soft">
                  <div className="mono" style={{ fontSize: 11 }}>
                    SHA-256: {lastExport.sha256} ({lastExport.byte_size} bytes)
                  </div>
                  <pre className="mono" style={{ margin: "8px 0 0", maxHeight: 160, overflow: "auto", whiteSpace: "pre-wrap" }}>
                    {lastExport.preview_excerpt}
                  </pre>
                </div>
              )}
            </form>

            <div className="card-surface" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
              <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>CA Audit Pack (.zip) &amp; GST Returns Prep</h2>
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  if (auditZipPath.trim()) void exportAuditPack(activeBatch.id, auditZipPath.trim());
                }}
                style={{ display: "flex", gap: 8, flexWrap: "wrap" }}
              >
                <input
                  className="field-input"
                  style={{ flex: 1, minWidth: 220 }}
                  value={auditZipPath}
                  onChange={(e) => setAuditZipPath(e.target.value)}
                  placeholder="/path/to/ca_audit_pack.zip"
                  aria-label="CA Audit Pack destination path"
                />
                {isTauriRuntime() && (
                  <button
                    type="button"
                    className="btn-outline-sm"
                    onClick={async () => {
                      const picked = await save({ filters: [{ name: "ZIP", extensions: ["zip"] }] });
                      if (typeof picked === "string") setAuditZipPath(picked);
                    }}
                  >
                    Browse ZIP…
                  </button>
                )}
                <button type="submit" className="btn-primary" disabled={busy || !auditZipPath.trim()}>
                  <Archive size={14} /> Export CA Audit Pack
                </button>
              </form>
              {lastAuditPack && (
                <div className="card-soft mono" style={{ fontSize: 11 }}>
                  Archive: {lastAuditPack.zip_path} ({lastAuditPack.zip_byte_size} bytes) · SHA-256: {lastAuditPack.zip_sha256}
                </div>
              )}

              <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center", borderTop: "1px solid var(--color-hairline)", paddingTop: 10 }}>
                <button
                  type="button"
                  className="btn-continue"
                  disabled={busy}
                  onClick={() => void generateGstr1Report(activeBatch.id)}
                >
                  <FileCheck2 size={14} /> Generate GSTR-1 Summary
                </button>
                <input
                  className="field-input"
                  style={{ flex: 1, minWidth: 200 }}
                  value={gstr2bCsvPath}
                  onChange={(e) => setGstr2bCsvPath(e.target.value)}
                  placeholder="/path/to/gstr2b_portal.csv"
                  aria-label="GSTR-2B CSV path"
                />
                {isTauriRuntime() && (
                  <button
                    type="button"
                    className="btn-outline-sm"
                    onClick={async () => {
                      const picked = await open({ filters: [{ name: "CSV", extensions: ["csv"] }] });
                      if (typeof picked === "string") setGstr2bCsvPath(picked);
                    }}
                  >
                    Pick 2B CSV…
                  </button>
                )}
                <button
                  type="button"
                  className="btn-outline-sm"
                  disabled={busy || !gstr2bCsvPath.trim()}
                  onClick={() => void reconcileGstr2b(activeBatch.id, gstr2bCsvPath.trim())}
                >
                  Reconcile GSTR-2B
                </button>
              </div>
              {gstr1Report && (
                <div className="card-soft" style={{ fontSize: 12 }}>
                  <strong>GSTR-1:</strong> B2B={gstr1Report.b2b.length} · B2C buckets={gstr1Report.b2c_summary.length} · CDNR={gstr1Report.cdnr.length} · HSN={gstr1Report.hsn_summary.length} · Taxable={gstr1Report.total_taxable} · Tax={gstr1Report.total_tax}
                </div>
              )}
              {gstr2bReport && (
                <div className="card-soft" style={{ fontSize: 12 }}>
                  <strong>GSTR-2B Reconcile:</strong> Matched={gstr2bReport.matched_count} · Tax Mismatch={gstr2bReport.tax_mismatch_count} · Missing in Books={gstr2bReport.missing_in_books_count} · Missing in 2B={gstr2bReport.missing_in_2b_count}
                </div>
              )}
            </div>
          </div>
        )}
      </div>
    </div>
  );
};

export const PostingMonitorScreen: React.FC = () => {
  const {
    batches,
    activeBatchId,
    connections,
    activeConnectionId,
    postingChunks,
    startPosting,
    retryChunk,
    setScreen,
    busy,
  } = useWorkbench();
  const [chunkSize, setChunkSize] = useState(100);
  const activeBatch = batches.find((b) => b.id === activeBatchId) ?? batches[0] ?? null;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-lg)" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12 }}>
        <div>
          <h1 style={{ margin: 0, fontSize: 24, fontWeight: 700 }}>Posting Monitor</h1>
          <p style={{ margin: "4px 0 0", color: "var(--color-ink-muted)" }}>
            Bounded chunked transmission. Uncertain outcomes require reconciliation and cannot be retried blindly.
          </p>
        </div>
        <button type="button" className="btn-outline-sm" onClick={() => setScreen("reconciliation")}>
          Open Reconciliation
        </button>
      </div>

      <div className="card-surface" style={{ display: "flex", gap: 12, alignItems: "center", flexWrap: "wrap" }}>
        <select
          className="select-dropdown"
          value={activeConnectionId ?? ""}
          onChange={(e) => useWorkbench.setState({ activeConnectionId: e.target.value || null })}
          aria-label="Target Tally connection"
        >
          {connections.length === 0 ? (
            <option value="">Configure a Tally connection first</option>
          ) : (
            connections.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name} ({c.host}:{c.port})
              </option>
            ))
          )}
        </select>
        <label style={{ fontSize: 12, fontWeight: 600, display: "flex", alignItems: "center", gap: 6 }}>
          Chunk Size
          <input
            type="number"
            min={1}
            max={500}
            className="field-input"
            style={{ width: 84 }}
            value={chunkSize}
            onChange={(e) => setChunkSize(Math.max(1, Number(e.target.value)))}
          />
        </label>
        <button
          type="button"
          className="btn-primary"
          disabled={
            busy ||
            !activeBatch ||
            !activeConnectionId ||
            !["Approved", "PartiallyPosted"].includes(activeBatch.state)
          }
          onClick={() => {
            if (activeBatch && activeConnectionId) {
              void startPosting(activeBatch.id, activeConnectionId, chunkSize);
            }
          }}
        >
          <Send size={14} /> Post Approved Batch to Tally
        </button>
      </div>

      <div className="data-table-wrap">
        <table className="data-table">
          <thead>
            <tr>
              <th>Chunk #</th>
              <th>Kind</th>
              <th>Status</th>
              <th>Attempts</th>
              <th>Payload SHA-256</th>
              <th>Retry</th>
            </tr>
          </thead>
          <tbody>
            {postingChunks.length === 0 ? (
              <tr>
                <td colSpan={6} style={{ textAlign: "center", color: "var(--color-ink-muted)", padding: 24 }}>
                  No posting chunks recorded for the selected batch.
                </td>
              </tr>
            ) : (
              postingChunks.map((c) => (
                <tr key={c.id}>
                  <td className="tabular-nums">{c.chunk_index + 1}</td>
                  <td>{c.chunk_kind}</td>
                  <td>
                    <span
                      className={`badge ${
                        c.status === "ConfirmedImported"
                          ? "badge-ok"
                          : c.status === "OutcomeUncertain"
                          ? "badge-warn"
                          : c.status === "ConfirmedRejected"
                          ? "badge-err"
                          : "badge-neutral"
                      }`}
                    >
                      {c.status}
                    </span>
                  </td>
                  <td className="tabular-nums">{c.attempt_count}</td>
                  <td className="mono">{c.payload_sha256.slice(0, 16)}…</td>
                  <td>
                    <button
                      type="button"
                      className="btn-outline-sm"
                      disabled={busy || !c.can_safe_retry || !activeBatch || !activeConnectionId}
                      onClick={() => {
                        if (activeBatch && activeConnectionId) {
                          void retryChunk(activeBatch.id, c.id, activeConnectionId);
                        }
                      }}
                    >
                      <RefreshCw size={12} /> Safe Retry
                    </button>
                  </td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
};

export const ReconciliationScreen: React.FC = () => {
  const {
    batches,
    activeBatchId,
    reconciliations,
    twoWayDiff,
    duplicateForensics,
    recordManualReconciliation,
    createReversalBatch,
    runTwoWayDiff,
    runDuplicateForensics,
    busy,
  } = useWorkbench();

  const activeBatch = batches.find((b) => b.id === activeBatchId) ?? batches[0] ?? null;
  const [outcome, setOutcome] = useState<
    "ConfirmedImported" | "ConfirmedRejected" | "PartiallyImported" | "ManualVerificationRequired"
  >("ConfirmedImported");
  const [confirmedCount, setConfirmedCount] = useState(0);
  const [rejectedCount, setRejectedCount] = useState(0);
  const [note, setNote] = useState("");
  const [revDate, setRevDate] = useState("2026-03-31");
  const [daybookXmlPath, setDaybookXmlPath] = useState("");

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-lg)" }}>
      <div>
        <h1 style={{ margin: 0, fontSize: 24, fontWeight: 700 }}>Reconciliation</h1>
        <p style={{ margin: "4px 0 0", color: "var(--color-ink-muted)" }}>
          Compare expected batch counts against Tally responses, resolve uncertain outcomes, or draft explicit reversal vouchers.
        </p>
      </div>

      {activeBatch && (
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(340px, 1fr))", gap: "var(--space-lg)" }}>
          <form
            className="card-surface"
            onSubmit={(e) => {
              e.preventDefault();
              void recordManualReconciliation(
                activeBatch.id,
                null,
                outcome,
                confirmedCount,
                rejectedCount,
                note
              );
              setNote("");
            }}
            style={{ display: "flex", flexDirection: "column", gap: 10 }}
          >
            <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>Record Manual Tally Verification</h2>
            <select
              className="select-dropdown"
              value={outcome}
              onChange={(e) => setOutcome(e.target.value as typeof outcome)}
              aria-label="Reconciliation outcome"
            >
              <option value="ConfirmedImported">ConfirmedImported</option>
              <option value="PartiallyImported">PartiallyImported</option>
              <option value="ConfirmedRejected">ConfirmedRejected</option>
              <option value="ManualVerificationRequired">ManualVerificationRequired</option>
            </select>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
              <label style={{ fontSize: 12, fontWeight: 600 }}>
                Confirmed Count
                <input
                  type="number"
                  min={0}
                  className="field-input"
                  style={{ width: "100%" }}
                  value={confirmedCount}
                  onChange={(e) => setConfirmedCount(Number(e.target.value))}
                />
              </label>
              <label style={{ fontSize: 12, fontWeight: 600 }}>
                Rejected Count
                <input
                  type="number"
                  min={0}
                  className="field-input"
                  style={{ width: "100%" }}
                  value={rejectedCount}
                  onChange={(e) => setRejectedCount(Number(e.target.value))}
                />
              </label>
            </div>
            <input
              className="field-input"
              value={note}
              onChange={(e) => setNote(e.target.value)}
              placeholder="Verification evidence / DayBook check note"
              required
            />
            <button type="submit" className="btn-continue" disabled={busy || !note.trim()}>
              Save Audited Verification
            </button>
          </form>

          <form
            className="card-surface"
            onSubmit={(e) => {
              e.preventDefault();
              void createReversalBatch(activeBatch.id, revDate);
            }}
            style={{ display: "flex", flexDirection: "column", gap: 10 }}
          >
            <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>Explicit Reversal Workflow</h2>
            <p style={{ margin: 0, fontSize: 12, color: "var(--color-ink-muted)" }}>
              Reversing a posted batch never deletes batch or audit history; it creates a new reviewable draft batch with opposite Dr/Cr Journal entries.
            </p>
            <label style={{ fontSize: 12, fontWeight: 600 }}>
              Reversal Voucher Date
              <input
                type="date"
                className="field-input"
                style={{ width: "100%" }}
                value={revDate}
                onChange={(e) => setRevDate(e.target.value)}
                required
              />
            </label>
            <button type="submit" className="btn-outline-sm" disabled={busy}>
              Draft Reversal Batch
            </button>
          </form>
        </div>
      )}

      <div className="card-surface" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 10 }}>
          <div>
            <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>Two-Way Tally DayBook Diff &amp; Cross-Batch Duplicate Forensics</h2>
            <p style={{ margin: "2px 0 0", fontSize: 12, color: "var(--color-ink-muted)" }}>
              Compare local vouchers against a Tally DayBook XML export or scan prior batches for duplicate vouchers.
            </p>
          </div>
          <button
            type="button"
            className="btn-outline-sm"
            disabled={busy || !activeBatch}
            onClick={() => activeBatch && void runDuplicateForensics(activeBatch.id)}
          >
            Scan Cross-Batch Duplicates
          </button>
        </div>

        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (activeBatch && daybookXmlPath.trim()) {
              void runTwoWayDiff(activeBatch.id, daybookXmlPath.trim());
            }
          }}
          style={{ display: "flex", gap: 8, flexWrap: "wrap" }}
        >
          <input
            className="field-input"
            style={{ flex: 1, minWidth: 240 }}
            value={daybookXmlPath}
            onChange={(e) => setDaybookXmlPath(e.target.value)}
            placeholder="/path/to/tally_daybook_export.xml"
            aria-label="Tally DayBook XML path"
          />
          {isTauriRuntime() && (
            <button
              type="button"
              className="btn-outline-sm"
              onClick={async () => {
                const picked = await open({ filters: [{ name: "XML", extensions: ["xml"] }] });
                if (typeof picked === "string") setDaybookXmlPath(picked);
              }}
            >
              Browse XML…
            </button>
          )}
          <button type="submit" className="btn-primary" disabled={busy || !activeBatch || !daybookXmlPath.trim()}>
            Run Two-Way DayBook Diff
          </button>
        </form>

        {twoWayDiff && (
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <div className="card-soft" style={{ fontSize: 12 }}>
              <strong>Summary:</strong> Local={twoWayDiff.total_local} · Tally={twoWayDiff.total_remote} · Matched={twoWayDiff.matched_count} · Mismatch={twoWayDiff.mismatch_count} · Missing in Tally={twoWayDiff.missing_in_tally_count} · Extra in Tally={twoWayDiff.extra_in_tally_count}
            </div>
            <div className="data-table-wrap" style={{ maxHeight: 240 }}>
              <table className="data-table">
                <thead>
                  <tr>
                    <th>Status</th>
                    <th>Voucher</th>
                    <th>Summary</th>
                  </tr>
                </thead>
                <tbody>
                  {twoWayDiff.items.slice(0, 100).map((it, idx) => (
                    <tr key={`${it.voucher_number}-${idx}`}>
                      <td><span className="badge badge-neutral">{it.status}</span></td>
                      <td>{it.voucher_type} {it.voucher_number}</td>
                      <td>{it.summary}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        )}

        {duplicateForensics && (
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <div className="card-soft" style={{ fontSize: 12 }}>
              <strong>Duplicate Scan ({duplicateForensics.scanned_candidates} vs {duplicateForensics.scanned_historical} prior):</strong> Exact={duplicateForensics.exact_count} · Composite={duplicateForensics.composite_count} · Fuzzy={duplicateForensics.fuzzy_count}
            </div>
            {duplicateForensics.findings.length > 0 && (
              <div className="data-table-wrap" style={{ maxHeight: 220 }}>
                <table className="data-table">
                  <thead>
                    <tr>
                      <th>Kind</th>
                      <th>Confidence</th>
                      <th>Voucher</th>
                      <th>Reason</th>
                    </tr>
                  </thead>
                  <tbody>
                    {duplicateForensics.findings.slice(0, 100).map((f, idx) => (
                      <tr key={`${f.candidate_voucher_id}-${idx}`}>
                        <td><span className="badge badge-warn">{f.match_kind}</span></td>
                        <td className="tabular-nums">{(f.confidence_bps / 100).toFixed(0)}%</td>
                        <td>{f.candidate_voucher_type} {f.candidate_voucher_number}</td>
                        <td>{f.reason}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </div>
        )}
      </div>

      <div className="data-table-wrap">
        <table className="data-table">
          <thead>
            <tr>
              <th>Outcome</th>
              <th>Expected</th>
              <th>Confirmed</th>
              <th>Rejected</th>
              <th>Ignored/Altered</th>
              <th>Verified By</th>
              <th>Timestamp</th>
            </tr>
          </thead>
          <tbody>
            {reconciliations.length === 0 ? (
              <tr>
                <td colSpan={7} style={{ textAlign: "center", color: "var(--color-ink-muted)", padding: 24 }}>
                  No reconciliation records yet for the active batch.
                </td>
              </tr>
            ) : (
              reconciliations.map((r) => (
                <tr key={r.id}>
                  <td><span className="badge badge-neutral">{r.outcome}</span></td>
                  <td className="tabular-nums">{r.expected_count}</td>
                  <td className="tabular-nums">{r.confirmed_count}</td>
                  <td className="tabular-nums">{r.rejected_count}</td>
                  <td className="tabular-nums">{r.ignored_or_altered_count}</td>
                  <td>{r.verified_by}</td>
                  <td className="tabular-nums">{r.verified_at}</td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
};

export const ConnectionManagerScreen: React.FC = () => {
  const {
    connections,
    activeConnectionId,
    connectionTest,
    saveConnection,
    testConnection,
    fetchMastersFromTally,
    busy,
  } = useWorkbench();

  const [name, setName] = useState("Local TallyPrime");
  const [host, setHost] = useState("127.0.0.1");
  const [port, setPort] = useState(9000);
  const [allowLan, setAllowLan] = useState(false);
  const [lanAck, setLanAck] = useState(false);
  const [profile, setProfile] = useState<"TallyErp9_6x" | "TallyPrime_1_to_6" | "TallyPrime_7_Plus">("TallyPrime_1_to_6");

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-lg)" }}>
      <div>
        <h1 style={{ margin: 0, fontSize: 24, fontWeight: 700 }}>Connection Manager</h1>
        <p style={{ margin: "4px 0 0", color: "var(--color-ink-muted)" }}>
          Defaults strictly to localhost (`127.0.0.1:9000`). LAN access requires explicit opt-in and security acknowledgment.
        </p>
      </div>

      <form
        className="card-surface"
        onSubmit={(e) => {
          e.preventDefault();
          void saveConnection({
            name,
            host,
            port,
            use_tls: false,
            allow_lan: allowLan,
            lan_warning_acknowledged: lanAck,
            release_profile: profile,
            connect_timeout_ms: 5000,
            request_timeout_ms: 30000,
          });
        }}
        style={{ display: "flex", flexDirection: "column", gap: 12 }}
      >
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))", gap: 10 }}>
          <label style={{ fontSize: 12, fontWeight: 600 }}>
            Profile Name
            <input className="field-input" style={{ width: "100%" }} value={name} onChange={(e) => setName(e.target.value)} />
          </label>
          <label style={{ fontSize: 12, fontWeight: 600 }}>
            Host
            <input className="field-input" style={{ width: "100%" }} value={host} onChange={(e) => setHost(e.target.value)} />
          </label>
          <label style={{ fontSize: 12, fontWeight: 600 }}>
            Port
            <input
              type="number"
              className="field-input"
              style={{ width: "100%" }}
              value={port}
              onChange={(e) => setPort(Number(e.target.value))}
            />
          </label>
          <label style={{ fontSize: 12, fontWeight: 600 }}>
            Tally Release Profile
            <select
              className="select-dropdown"
              style={{ width: "100%" }}
              value={profile}
              onChange={(e) => setProfile(e.target.value as typeof profile)}
            >
              <option value="TallyPrime_7_Plus">TallyPrime 7.0+ (XML + Native JSON)</option>
              <option value="TallyPrime_1_to_6">TallyPrime 1.x–6.x (XML)</option>
              <option value="TallyErp9_6x">Tally.ERP 9 6.x (Legacy XML)</option>
            </select>
          </label>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 16, flexWrap: "wrap" }}>
          <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12 }}>
            <button
              type="button"
              role="switch"
              aria-checked={allowLan}
              className="toggle-switch"
              onClick={() => setAllowLan(!allowLan)}
            >
              <span className="toggle-switch-knob" />
            </button>
            Allow non-localhost LAN host
          </label>
          {allowLan && (
            <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--color-accent)", fontWeight: 600 }}>
              <input type="checkbox" checked={lanAck} onChange={(e) => setLanAck(e.target.checked)} />
              <ShieldAlert size={14} /> I acknowledge HTTP XML over LAN is unencrypted unless tunneled
            </label>
          )}
        </div>

        <div style={{ display: "flex", gap: 10 }}>
          <button type="submit" className="btn-primary" disabled={busy}>
            Save Connection Profile
          </button>
          <button
            type="button"
            className="btn-continue"
            disabled={busy || !activeConnectionId}
            onClick={() => activeConnectionId && void testConnection(activeConnectionId)}
          >
            Test Connection
          </button>
          <button
            type="button"
            className="btn-outline-sm"
            disabled={busy || !activeConnectionId}
            onClick={() => activeConnectionId && void fetchMastersFromTally(activeConnectionId)}
          >
            Fetch Ledgers Snapshot
          </button>
        </div>
      </form>

      {connectionTest && (
        <div className="card-surface">
          <strong>Connection Test Result:</strong>{" "}
          <span className={`badge ${connectionTest.reachable ? "badge-ok" : "badge-err"}`}>
            {connectionTest.reachable ? "Reachable" : "Unreachable"}
          </span>
          <div style={{ marginTop: 6, fontSize: 13 }}>{connectionTest.notes}</div>
          {connectionTest.companies.length > 0 && (
            <div style={{ marginTop: 6, fontSize: 12 }}>
              Detected Companies: {connectionTest.companies.join(", ")}
            </div>
          )}
        </div>
      )}

      {connections.length > 0 && (
        <div className="data-table-wrap">
          <table className="data-table">
            <thead>
              <tr>
                <th>Name</th>
                <th>Endpoint</th>
                <th>Profile</th>
                <th>LAN</th>
              </tr>
            </thead>
            <tbody>
              {connections.map((c) => (
                <tr key={c.id}>
                  <td>{c.name}</td>
                  <td className="mono">{c.host}:{c.port}</td>
                  <td>{c.release_profile}</td>
                  <td>{c.allow_lan ? "Enabled" : "Localhost only"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
};

export const SettingsBackupScreen: React.FC = () => {
  const { auditEvents, workspaces, companies, batches, vouchers, issues, loadAuditEvents, setError, setNotice } = useWorkbench();
  const [backupPath, setBackupPath] = useState("");
  const [createPassphrase, setCreatePassphrase] = useState("");
  const [verifyPath, setVerifyPath] = useState("");
  const [verifyPassphrase, setVerifyPassphrase] = useState("");
  const [manifestJson, setManifestJson] = useState("");

  const handleCreateBackup = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      if (createPassphrase.trim()) {
        const m = await api.backupCreateEncrypted(backupPath.trim(), createPassphrase);
        setManifestJson(JSON.stringify(m, null, 2));
        setNotice(`Encrypted AES-256-GCM backup created (SHA-256 ${m.ciphertext_sha256})`);
      } else {
        const m = await api.backupCreate(backupPath.trim());
        setManifestJson(JSON.stringify(m, null, 2));
        setNotice(`Backup created with SHA-256 ${m.sha256}`);
      }
    } catch (err) {
      setError(String(err));
    }
  };

  const handleVerifyBackup = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      const ok = verifyPassphrase.trim()
        ? await api.backupVerifyEncrypted(verifyPath.trim(), verifyPassphrase)
        : await api.backupVerify(verifyPath.trim());
      setNotice(
        ok
          ? verifyPassphrase.trim()
            ? "Encrypted backup decrypted and passed SQLite integrity & FK verification"
            : "Backup passed SQLite integrity & foreign-key verification"
          : "Verification failed"
      );
    } catch (err) {
      setError(String(err));
    }
  };

  const downloadSupportSummary = () => {
    const summary = {
      generated_at: new Date().toISOString(),
      product: "openTally",
      report_type: "redacted_support_summary",
      runtime: isTauriRuntime() ? "tauri_desktop" : "browser_preview",
      counts: {
        workspaces: workspaces.length,
        companies: companies.length,
        batches: batches.length,
        vouchers_in_current_view: vouchers.length,
        validation_issues_in_current_view: issues.length,
        loaded_audit_events: auditEvents.length,
      },
      notice: "This report intentionally excludes spreadsheet cells, voucher values, company names, file paths, connection endpoints, passphrases, and secrets.",
    };
    const url = URL.createObjectURL(new Blob([JSON.stringify(summary, null, 2)], { type: "application/json" }));
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = "opentally-redacted-support-summary.json";
    anchor.click();
    URL.revokeObjectURL(url);
    setNotice("Redacted support summary downloaded; review it before attaching it to an issue.");
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-lg)" }}>
      <div>
        <h1 style={{ margin: 0, fontSize: 24, fontWeight: 700 }}>Settings, Backup &amp; Audit Trail</h1>
        <p style={{ margin: "4px 0 0", color: "var(--color-ink-muted)" }}>
          Online SHA-256 verified SQLite backups (with optional AES-256-GCM encryption) and immutable local audit history.
        </p>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(340px, 1fr))", gap: "var(--space-lg)" }}>
        <form className="card-surface" onSubmit={(e) => void handleCreateBackup(e)} style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>Create SQLite Backup</h2>
          <input
            className="field-input"
            value={backupPath}
            onChange={(e) => setBackupPath(e.target.value)}
            placeholder="/path/to/opentally-backup.otbak"
            required
          />
          <input
            type="password"
            className="field-input"
            value={createPassphrase}
            onChange={(e) => setCreatePassphrase(e.target.value)}
            placeholder="Optional AES-256-GCM passphrase (min 8 chars)"
            aria-label="Create backup passphrase"
          />
          <button type="submit" className="btn-primary" disabled={!backupPath.trim()}>
            <ShieldCheck size={14} /> {createPassphrase.trim() ? "Create Encrypted Backup" : "Create Verified Backup"}
          </button>
          {manifestJson && (
            <pre className="card-soft mono" style={{ margin: 0, overflow: "auto" }}>{manifestJson}</pre>
          )}
        </form>

        <form className="card-surface" onSubmit={(e) => void handleVerifyBackup(e)} style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>Verify Backup Integrity</h2>
          <input
            className="field-input"
            value={verifyPath}
            onChange={(e) => setVerifyPath(e.target.value)}
            placeholder="/path/to/opentally-backup.otbak"
            required
          />
          <input
            type="password"
            className="field-input"
            value={verifyPassphrase}
            onChange={(e) => setVerifyPassphrase(e.target.value)}
            placeholder="Passphrase (if AES-256-GCM encrypted)"
            aria-label="Verify backup passphrase"
          />
          <button type="submit" className="btn-continue" disabled={!verifyPath.trim()}>
            Run Integrity &amp; FK Check
          </button>
        </form>
      </div>

      <section className="card-surface">
        <h2 style={{ margin: "0 0 6px", fontSize: 16, fontWeight: 700 }}>Support Diagnostics</h2>
        <p style={{ margin: "0 0 12px", color: "var(--color-ink-muted)", fontSize: 13 }}>
          Download a small, redacted runtime summary for a GitHub issue. It contains counts only—never vouchers, spreadsheet cells, company names, paths, credentials, or passphrases.
        </p>
        <button type="button" className="btn-outline-sm" onClick={downloadSupportSummary}>
          Download Redacted Support Summary
        </button>
      </section>

      <div className="card-surface">
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 10 }}>
          <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>Immutable Audit Trail</h2>
          <button type="button" className="btn-outline-sm" onClick={() => void loadAuditEvents()}>
            Refresh Audit Log
          </button>
        </div>
        <div className="data-table-wrap" style={{ maxHeight: 360 }}>
          <table className="data-table">
            <thead>
              <tr>
                <th>Timestamp</th>
                <th>Action</th>
                <th>Entity</th>
                <th>Actor</th>
                <th>Summary</th>
              </tr>
            </thead>
            <tbody>
              {auditEvents.length === 0 ? (
                <tr>
                  <td colSpan={5} style={{ textAlign: "center", color: "var(--color-ink-muted)", padding: 20 }}>
                    No audit events loaded.
                  </td>
                </tr>
              ) : (
                auditEvents.map((ev) => (
                  <tr key={ev.id}>
                    <td className="tabular-nums">{ev.created_at}</td>
                    <td><span className="badge badge-neutral">{ev.action}</span></td>
                    <td className="mono">{ev.entity_type}:{ev.entity_id.slice(0, 8)}</td>
                    <td>{ev.actor}</td>
                    <td>{ev.summary}</td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
};
