import React, { useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import type { ColumnDef } from "@tanstack/react-table";
import {
  ArrowUpRight,
  Check,
  Edit3,
  GitMerge,
  Redo2,
  Scale,
  Scissors,
  Sparkles,
  Undo2,
  Upload,
} from "lucide-react";
import { isTauriRuntime } from "../api/tauri";
import { VirtualTable } from "../components/VirtualTable";
import { useWorkbench } from "../store/workbench";
import type {
  MasterDto,
  ValidationIssueDto,
  VoucherDto,
  VoucherEntryEditDto,
} from "../types/ipc";

export const GroupingScreen: React.FC = () => {
  const { vouchers, splitVoucher, mergeVouchers, busy } = useWorkbench();
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [splitTargetId, setSplitTargetId] = useState<string>("");
  const [splitRowInput, setSplitRowInput] = useState<string>("");

  const toggleSelect = (id: string) => {
    setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-lg)" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12 }}>
        <div>
          <h1 style={{ margin: 0, fontSize: 24, fontWeight: 700 }}>Grouping Workspace</h1>
          <p style={{ margin: "4px 0 0", color: "var(--color-ink-muted)" }}>
            Inspect explainable grouping keys, merge multiple groups, or split rows prior to batch posting.
          </p>
        </div>
        <button
          type="button"
          className="btn-continue"
          disabled={busy || selectedIds.length < 2}
          onClick={() => {
            const [target, ...rest] = selectedIds;
            void mergeVouchers(target, rest);
            setSelectedIds([]);
          }}
        >
          <GitMerge size={14} /> Merge Selected ({selectedIds.length})
        </button>
      </div>

      <form
        className="card-surface"
        style={{ display: "flex", gap: 10, alignItems: "center", flexWrap: "wrap" }}
        onSubmit={(e) => {
          e.preventDefault();
          const rowIds = splitRowInput
            .split(",")
            .map((s) => s.trim())
            .filter(Boolean);
          if (splitTargetId && rowIds.length > 0) {
            void splitVoucher(splitTargetId, rowIds);
            setSplitRowInput("");
          }
        }}
      >
        <select
          className="select-dropdown"
          aria-label="Voucher to split"
          value={splitTargetId}
          onChange={(e) => setSplitTargetId(e.target.value)}
        >
          <option value="">Select multi-row voucher to split…</option>
          {vouchers.map((v) => (
            <option key={v.id} value={v.id}>
              {v.voucher_type} {v.voucher_number || v.id.slice(0, 8)} ({v.row_numbers.length} rows)
            </option>
          ))}
        </select>
        <input
          className="field-input"
          style={{ flex: 1, minWidth: 220 }}
          value={splitRowInput}
          onChange={(e) => setSplitRowInput(e.target.value)}
          placeholder="SourceRowId UUIDs to split out (comma-separated)"
          aria-label="SourceRowId UUIDs to split"
        />
        <button type="submit" className="btn-outline-sm" disabled={busy || !splitTargetId || !splitRowInput.trim()}>
          <Scissors size={12} /> Split Group
        </button>
      </form>

      <div className="data-table-wrap">
        <table className="data-table">
          <thead>
            <tr>
              <th>Merge</th>
              <th>Type / No</th>
              <th>Date</th>
              <th>Rows</th>
              <th>Grouping Key &amp; Explanation</th>
              <th>Dr / Cr</th>
            </tr>
          </thead>
          <tbody>
            {vouchers.length === 0 ? (
              <tr>
                <td colSpan={6} style={{ textAlign: "center", color: "var(--color-ink-muted)", padding: 24 }}>
                  No grouped vouchers yet. Run Mapping &amp; Pipeline first.
                </td>
              </tr>
            ) : (
              vouchers.map((v) => (
                <tr key={v.id}>
                  <td>
                    <input
                      type="checkbox"
                      checked={selectedIds.includes(v.id)}
                      onChange={() => toggleSelect(v.id)}
                      aria-label={`Select voucher ${v.voucher_number || v.id}`}
                    />
                  </td>
                  <td>
                    <strong>{v.voucher_type}</strong> {v.voucher_number || "—"}
                  </td>
                  <td className="tabular-nums">{v.voucher_date}</td>
                  <td className="tabular-nums">Rows {v.row_numbers.join(", ")}</td>
                  <td style={{ fontSize: 12 }}>
                    <div className="mono">{v.grouping_key}</div>
                    <div style={{ color: "var(--color-ink-muted)" }}>{v.grouping_explanation}</div>
                  </td>
                  <td className="tabular-nums">
                    {v.total_debit} / {v.total_credit}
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

export const VoucherExplorerScreen: React.FC<{ searchQuery: string }> = ({ searchQuery }) => {
  const {
    vouchers,
    selectedVoucherId,
    narrationRules,
    canUndo,
    canRedo,
    createBatch,
    updateVoucherInline,
    bulkEditVouchers,
    applyBankNarrationRules,
    setNarrationRules,
    undoVouchers,
    redoVouchers,
    setScreen,
    busy,
  } = useWorkbench();
  const [batchName, setBatchName] = useState("Batch-01");
  const [selectedVoucherIds, setSelectedVoucherIds] = useState<string[]>([]);
  const [bulkMode, setBulkMode] = useState<"replace-ledger" | "find-narration" | "bank-rules" | null>(null);
  const [bulkFrom, setBulkFrom] = useState("");
  const [bulkTo, setBulkTo] = useState("");
  const [bankLedgerName, setBankLedgerName] = useState("HDFC Bank");
  const [newRulePattern, setNewRulePattern] = useState("");
  const [newRuleVtype, setNewRuleVtype] = useState("Payment");
  const [newRuleLedger, setNewRuleLedger] = useState("");

  // Inline edit draft state
  const [editingId, setEditingId] = useState<string | null>(null);
  const [draftType, setDraftType] = useState("Sales");
  const [draftDate, setDraftDate] = useState("");
  const [draftNumber, setDraftNumber] = useState("");
  const [draftReference, setDraftReference] = useState("");
  const [draftParty, setDraftParty] = useState("");
  const [draftNarration, setDraftNarration] = useState("");
  const [draftEntries, setDraftEntries] = useState<VoucherEntryEditDto[]>([]);

  const filtered = useMemo(() => {
    if (!searchQuery.trim()) return vouchers;
    const q = searchQuery.toLowerCase();
    return vouchers.filter(
      (v) =>
        v.voucher_number.toLowerCase().includes(q) ||
        (v.party_ledger ?? "").toLowerCase().includes(q) ||
        v.entries.some((e) => e.ledger_name.toLowerCase().includes(q))
    );
  }, [vouchers, searchQuery]);

  const activeVoucher =
    filtered.find((v) => v.id === selectedVoucherId) ?? filtered[0] ?? null;

  const startEditing = (v: VoucherDto) => {
    setEditingId(v.id);
    setDraftType(v.voucher_type);
    setDraftDate(v.voucher_date);
    setDraftNumber(v.voucher_number);
    setDraftReference(v.reference);
    setDraftParty(v.party_ledger ?? "");
    setDraftNarration(v.narration);
    setDraftEntries(
      v.entries.map((e) => ({
        id: e.id,
        ledger_name: e.ledger_name,
        direction: e.direction,
        amount: e.amount,
        is_party_line: e.is_party_line,
      }))
    );
  };

  const toggleBulkSelect = (id: string) => {
    setSelectedVoucherIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
    );
  };

  const columns = useMemo<ColumnDef<VoucherDto, unknown>[]>(
    () => [
      {
        id: "select",
        header: "Sel",
        cell: (i) => {
          const vid = i.row.original.id;
          return (
            <input
              type="checkbox"
              checked={selectedVoucherIds.includes(vid)}
              onClick={(e) => e.stopPropagation()}
              onChange={() => toggleBulkSelect(vid)}
              aria-label={`Select voucher ${i.row.original.voucher_number || vid}`}
            />
          );
        },
      },
      { accessorKey: "voucher_date", header: "Date" },
      { accessorKey: "voucher_type", header: "Type" },
      { accessorKey: "voucher_number", header: "Number" },
      { accessorKey: "party_ledger", header: "Party Ledger" },
      {
        id: "debit",
        header: "Debit",
        cell: (i) => <span className="tabular-nums">{i.row.original.total_debit}</span>,
      },
      {
        id: "credit",
        header: "Credit",
        cell: (i) => <span className="tabular-nums">{i.row.original.total_credit}</span>,
      },
      {
        id: "state",
        header: "Validation",
        cell: (i) => {
          const s = i.row.original.validation_state;
          const cls =
            s === "Valid" ? "badge-ok" : s === "HasErrors" ? "badge-err" : "badge-warn";
          return <span className={`badge ${cls}`}>{s}</span>;
        },
      },
    ],
    [selectedVoucherIds]
  );

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-md)" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12 }}>
        <div>
          <h1 style={{ margin: 0, fontSize: 24, fontWeight: 700 }}>Voucher Explorer</h1>
          <p style={{ margin: "4px 0 0", color: "var(--color-ink-muted)" }}>
            Inspect double-entry vouchers, edit fields inline, apply bulk fixes or round-off, and review GST metadata.
          </p>
        </div>
        <form
          style={{ display: "flex", gap: 8, alignItems: "center" }}
          onSubmit={(e) => {
            e.preventDefault();
            if (batchName.trim()) {
              void createBatch(batchName).then(() => setScreen("batches"));
            }
          }}
        >
          <input
            className="field-input"
            value={batchName}
            onChange={(e) => setBatchName(e.target.value)}
            aria-label="New batch name"
          />
          <button type="submit" className="btn-primary" disabled={busy || vouchers.length === 0}>
            Create Batch
          </button>
        </form>
      </div>

      {/* Bulk Operator Toolbar (v0.3.0) */}
      <div className="card-surface" style={{ display: "flex", flexWrap: "wrap", gap: 8, alignItems: "center", justifyContent: "space-between" }}>
        <div style={{ display: "flex", flexWrap: "wrap", gap: 8, alignItems: "center" }}>
          <span style={{ fontSize: 12, fontWeight: 600, color: "var(--color-ink-muted)" }}>
            {selectedVoucherIds.length > 0
              ? `${selectedVoucherIds.length} selected`
              : `All ${filtered.length} vouchers`}
          </span>
          <button
            type="button"
            className="btn-outline-sm"
            disabled={busy || filtered.length === 0}
            onClick={() => {
              setBulkMode(bulkMode === "replace-ledger" ? null : "replace-ledger");
              setBulkFrom("");
              setBulkTo("");
            }}
          >
            Replace Ledger…
          </button>
          <button
            type="button"
            className="btn-outline-sm"
            disabled={busy || filtered.length === 0}
            onClick={() => {
              setBulkMode(bulkMode === "find-narration" ? null : "find-narration");
              setBulkFrom("");
              setBulkTo("");
            }}
          >
            Find &amp; Replace Narration…
          </button>
          <button
            type="button"
            className="btn-continue"
            disabled={busy || vouchers.length === 0}
            onClick={() =>
              void bulkEditVouchers(
                selectedVoucherIds,
                { kind: "ApplyRoundOff", ledger_name: "Round Off", max_tolerance: "1.00" },
                "Auto Round-Off (≤ ₹1.00)"
              )
            }
          >
            <Scale size={12} /> Auto Round-Off (≤ ₹1.00)
          </button>
          <button
            type="button"
            className="btn-outline-sm"
            onClick={() => setBulkMode(bulkMode === "bank-rules" ? null : "bank-rules")}
          >
            <Sparkles size={12} /> Bank Narration Rules ({narrationRules.filter((r) => r.enabled).length})
          </button>
          {selectedVoucherIds.length > 0 && (
            <button type="button" className="btn-outline-sm" onClick={() => setSelectedVoucherIds([])}>
              Clear Selection
            </button>
          )}
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button
            type="button"
            className="btn-outline-sm"
            disabled={busy || !canUndo}
            onClick={() => void undoVouchers()}
            aria-label="Undo voucher edit"
          >
            <Undo2 size={12} /> Undo
          </button>
          <button
            type="button"
            className="btn-outline-sm"
            disabled={busy || !canRedo}
            onClick={() => void redoVouchers()}
            aria-label="Redo voucher edit"
          >
            <Redo2 size={12} /> Redo
          </button>
        </div>
      </div>

      {bulkMode === "bank-rules" && (
        <div className="card-surface" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 8 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <strong>Deterministic Bank Narration Rules</strong>
              <input
                className="field-input"
                value={bankLedgerName}
                onChange={(e) => setBankLedgerName(e.target.value)}
                aria-label="Bank ledger name"
                placeholder="Target Bank Ledger (e.g., HDFC Bank)"
              />
            </div>
            <button
              type="button"
              className="btn-primary"
              disabled={busy || vouchers.length === 0 || !bankLedgerName.trim()}
              onClick={() => void applyBankNarrationRules(bankLedgerName)}
            >
              Apply Narration Rules
            </button>
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
            <input
              className="field-input"
              value={newRulePattern}
              onChange={(e) => setNewRulePattern(e.target.value)}
              placeholder="Contains pattern (e.g., SWIGGY)"
              aria-label="New narration rule pattern"
            />
            <select
              className="select-dropdown"
              value={newRuleVtype}
              onChange={(e) => setNewRuleVtype(e.target.value)}
              aria-label="New rule voucher type"
            >
              <option value="Payment">Payment</option>
              <option value="Receipt">Receipt</option>
              <option value="Contra">Contra</option>
              <option value="Journal">Journal</option>
            </select>
            <input
              className="field-input"
              value={newRuleLedger}
              onChange={(e) => setNewRuleLedger(e.target.value)}
              placeholder="Counterparty Ledger (e.g., Staff Welfare)"
              aria-label="New rule target ledger"
            />
            <button
              type="button"
              className="btn-outline-sm"
              disabled={!newRulePattern.trim() || !newRuleLedger.trim()}
              onClick={() => {
                setNarrationRules([
                  ...narrationRules,
                  {
                    id: `custom-${Date.now()}`,
                    name: `${newRulePattern.trim()} -> ${newRuleLedger.trim()}`,
                    priority: 50,
                    match_kind: "Contains",
                    pattern: newRulePattern.trim(),
                    direction_filter: null,
                    target_voucher_type: newRuleVtype,
                    target_ledger: newRuleLedger.trim(),
                    enabled: true,
                  },
                ]);
                setNewRulePattern("");
                setNewRuleLedger("");
              }}
            >
              Add Rule
            </button>
          </div>
        </div>
      )}

      {bulkMode && bulkMode !== "bank-rules" && (
        <form
          className="card-surface"
          style={{ display: "flex", flexWrap: "wrap", gap: 8, alignItems: "center" }}
          onSubmit={(e) => {
            e.preventDefault();
            if (!bulkFrom.trim()) return;
            if (bulkMode === "replace-ledger" && bulkTo.trim()) {
              void bulkEditVouchers(
                selectedVoucherIds,
                { kind: "ReplaceLedger", from: bulkFrom.trim(), to: bulkTo.trim() },
                "Replace Ledger"
              );
              setBulkMode(null);
            } else if (bulkMode === "find-narration") {
              void bulkEditVouchers(
                selectedVoucherIds,
                { kind: "FindReplaceNarration", find: bulkFrom, replace: bulkTo },
                "Replace Narration"
              );
              setBulkMode(null);
            }
          }}
        >
          <input
            className="field-input"
            value={bulkFrom}
            onChange={(e) => setBulkFrom(e.target.value)}
            placeholder={bulkMode === "replace-ledger" ? "Find ledger name (exact)" : "Find narration text"}
            required
          />
          <input
            className="field-input"
            value={bulkTo}
            onChange={(e) => setBulkTo(e.target.value)}
            placeholder={bulkMode === "replace-ledger" ? "Replace with ledger name" : "Replacement narration text"}
          />
          <button type="submit" className="btn-primary" disabled={busy}>
            Apply Bulk Change
          </button>
          <button type="button" className="btn-outline-sm" onClick={() => setBulkMode(null)}>
            Cancel
          </button>
        </form>
      )}

      <div style={{ display: "grid", gridTemplateColumns: "minmax(460px, 1.4fr) minmax(340px, 1fr)", gap: "var(--space-lg)" }}>
        <VirtualTable
          data={filtered}
          columns={columns}
          height={480}
          selectedRowId={activeVoucher?.id ?? null}
          getRowId={(v) => v.id}
          onRowClick={(v) => {
            setEditingId(null);
            useWorkbench.setState({ selectedVoucherId: v.id });
          }}
          emptyText="No vouchers generated yet."
        />

        <div className="card-surface" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          {!activeVoucher ? (
            <div style={{ color: "var(--color-ink-muted)" }}>Select a voucher to inspect entries &amp; provenance.</div>
          ) : editingId === activeVoucher.id ? (
            <form
              style={{ display: "flex", flexDirection: "column", gap: 10 }}
              onSubmit={(e) => {
                e.preventDefault();
                void updateVoucherInline({
                  voucher_id: activeVoucher.id,
                  voucher_type: draftType,
                  voucher_date: draftDate,
                  voucher_number: draftNumber,
                  reference: draftReference,
                  party_ledger: draftParty.trim() || null,
                  narration: draftNarration,
                  entries: draftEntries,
                }).then(() => setEditingId(null));
              }}
            >
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>Edit Voucher Inline</h2>
                <button type="button" className="btn-outline-sm" onClick={() => setEditingId(null)}>
                  Cancel
                </button>
              </div>
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
                <label style={{ fontSize: 12, fontWeight: 600 }}>
                  Type
                  <select className="select-dropdown" style={{ width: "100%" }} value={draftType} onChange={(e) => setDraftType(e.target.value)}>
                    <option value="Sales">Sales</option>
                    <option value="Purchase">Purchase</option>
                    <option value="Payment">Payment</option>
                    <option value="Receipt">Receipt</option>
                    <option value="Journal">Journal</option>
                    <option value="Contra">Contra</option>
                    <option value="Debit Note">Debit Note</option>
                    <option value="Credit Note">Credit Note</option>
                  </select>
                </label>
                <label style={{ fontSize: 12, fontWeight: 600 }}>
                  Date (YYYY-MM-DD)
                  <input className="field-input" style={{ width: "100%" }} value={draftDate} onChange={(e) => setDraftDate(e.target.value)} required />
                </label>
                <label style={{ fontSize: 12, fontWeight: 600 }}>
                  Voucher Number
                  <input className="field-input" style={{ width: "100%" }} value={draftNumber} onChange={(e) => setDraftNumber(e.target.value)} />
                </label>
                <label style={{ fontSize: 12, fontWeight: 600 }}>
                  Party Ledger
                  <input className="field-input" style={{ width: "100%" }} value={draftParty} onChange={(e) => setDraftParty(e.target.value)} />
                </label>
              </div>
              <label style={{ fontSize: 12, fontWeight: 600 }}>
                Narration
                <input className="field-input" style={{ width: "100%" }} value={draftNarration} onChange={(e) => setDraftNarration(e.target.value)} />
              </label>

              <div className="data-table-wrap">
                <table className="data-table">
                  <thead>
                    <tr>
                      <th>Ledger</th>
                      <th>Dr/Cr</th>
                      <th>Amount</th>
                    </tr>
                  </thead>
                  <tbody>
                    {draftEntries.map((entry, idx) => (
                      <tr key={entry.id ?? idx}>
                        <td>
                          <input
                            className="field-input"
                            style={{ width: "100%" }}
                            value={entry.ledger_name}
                            aria-label={`Entry ${idx + 1} ledger`}
                            onChange={(e) => {
                              const next = [...draftEntries];
                              next[idx] = { ...entry, ledger_name: e.target.value };
                              setDraftEntries(next);
                            }}
                          />
                        </td>
                        <td>
                          <select
                            className="select-dropdown"
                            value={entry.direction}
                            aria-label={`Entry ${idx + 1} direction`}
                            onChange={(e) => {
                              const next = [...draftEntries];
                              next[idx] = { ...entry, direction: e.target.value as "Debit" | "Credit" };
                              setDraftEntries(next);
                            }}
                          >
                            <option value="Debit">Debit</option>
                            <option value="Credit">Credit</option>
                          </select>
                        </td>
                        <td>
                          <input
                            className="field-input tabular-nums"
                            style={{ width: 110 }}
                            value={entry.amount}
                            aria-label={`Entry ${idx + 1} amount`}
                            onChange={(e) => {
                              const next = [...draftEntries];
                              next[idx] = { ...entry, amount: e.target.value };
                              setDraftEntries(next);
                            }}
                          />
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>

              <button type="submit" className="btn-primary" disabled={busy}>
                <Check size={14} /> Save &amp; Revalidate
              </button>
            </form>
          ) : (
            <>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
                <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>
                  {activeVoucher.voucher_type} {activeVoucher.voucher_number || "—"}
                </h2>
                <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                  <span className={`badge ${activeVoucher.balanced ? "badge-ok" : "badge-err"}`}>
                    {activeVoucher.balanced ? "Balanced" : "Unbalanced"}
                  </span>
                  {activeVoucher.posting_state === "Unposted" && (
                    <button
                      type="button"
                      className="btn-outline-sm"
                      onClick={() => startEditing(activeVoucher)}
                    >
                      <Edit3 size={12} /> Edit Voucher
                    </button>
                  )}
                </div>
              </div>
              <div style={{ fontSize: 12, color: "var(--color-ink-muted)" }}>
                Date: <strong className="tabular-nums">{activeVoucher.voucher_date}</strong> · Party:{" "}
                <strong>{activeVoucher.party_ledger ?? "—"}</strong>
              </div>
              {activeVoucher.narration && (
                <div className="card-soft" style={{ fontSize: 12 }}>{activeVoucher.narration}</div>
              )}

              {activeVoucher.tax_details && activeVoucher.tax_details.length > 0 && (
                <div className="card-soft" style={{ display: "flex", flexWrap: "wrap", gap: 6, fontSize: 11 }}>
                  {activeVoucher.tax_details.map((t, i) => (
                    <React.Fragment key={i}>
                      <span className="badge badge-neutral">{t.supply_type}</span>
                      {t.party_gstin && <span className="badge badge-plum">GSTIN: {t.party_gstin}</span>}
                      {t.place_of_supply && <span className="badge badge-neutral">POS: {t.place_of_supply}</span>}
                      {t.hsn_sac && <span className="badge badge-neutral">HSN: {t.hsn_sac}</span>}
                      {t.reverse_charge && <span className="badge badge-warn">RCM</span>}
                      <span className="badge badge-neutral tabular-nums">
                        CGST {t.cgst_amount} · SGST {t.sgst_amount} · IGST {t.igst_amount}
                        {t.cess_amount !== "0.00" ? ` · Cess ${t.cess_amount}` : ""}
                      </span>
                    </React.Fragment>
                  ))}
                </div>
              )}

              <div className="data-table-wrap">
                <table className="data-table">
                  <thead>
                    <tr>
                      <th>Ledger</th>
                      <th>Dr/Cr</th>
                      <th>Amount ({activeVoucher.currency})</th>
                    </tr>
                  </thead>
                  <tbody>
                    {activeVoucher.entries.map((e) => (
                      <tr key={e.id}>
                        <td>
                          {e.ledger_name}
                          {e.bill_allocations && e.bill_allocations.length > 0 && (
                            <div style={{ fontSize: 11, color: "var(--color-ink-muted)" }}>
                              Bills:{" "}
                              {e.bill_allocations
                                .map((b) => `${b.bill_type} ${b.bill_name}${b.credit_period ? ` (${b.credit_period})` : ""}`)
                                .join(", ")}
                            </div>
                          )}
                          {e.cost_centre_allocations && e.cost_centre_allocations.length > 0 && (
                            <div style={{ fontSize: 11, color: "var(--color-ink-muted)" }}>
                              Cost Centres:{" "}
                              {e.cost_centre_allocations
                                .map((c) => `${c.cost_centre_name}: ${c.amount}`)
                                .join(", ")}
                            </div>
                          )}
                        </td>
                        <td>
                          <span className={`badge ${e.direction === "Debit" ? "badge-plum" : "badge-neutral"}`}>
                            {e.direction}
                          </span>
                        </td>
                        <td className="tabular-nums">{e.amount}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>

              {activeVoucher.inventory_lines && activeVoucher.inventory_lines.length > 0 && (
                <div className="data-table-wrap">
                  <table className="data-table">
                    <thead>
                      <tr>
                        <th>Stock Item</th>
                        <th>Qty</th>
                        <th>Rate / Disc%</th>
                        <th>Amount</th>
                      </tr>
                    </thead>
                    <tbody>
                      {activeVoucher.inventory_lines.map((item, idx) => (
                        <tr key={idx}>
                          <td>
                            <strong>{item.stock_item_name}</strong>
                            {(item.godown_name || item.batch_name) && (
                              <div style={{ fontSize: 11, color: "var(--color-ink-muted)" }}>
                                {item.godown_name ?? ""} {item.batch_name ? `Batch ${item.batch_name}` : ""}
                                {item.expiry_date ? ` (Exp ${item.expiry_date})` : ""}
                              </div>
                            )}
                          </td>
                          <td className="tabular-nums">{item.quantity} {item.unit_name}</td>
                          <td className="tabular-nums">
                            {item.rate}{item.discount_percent ? ` (-${item.discount_percent}%)` : ""}
                          </td>
                          <td className="tabular-nums">{item.amount}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}

              <div style={{ fontSize: 12, color: "var(--color-ink-muted)" }}>
                <strong>Source Provenance:</strong> Rows {activeVoucher.row_numbers.join(", ")} ·{" "}
                <span className="mono">{activeVoucher.cell_refs.slice(0, 6).join(", ")}</span>
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
};

export const ValidationCentreScreen: React.FC<{ searchQuery: string }> = ({ searchQuery }) => {
  const {
    issues,
    resolveIssue,
    bulkAcknowledgeWarnings,
    bulkEditVouchers,
    jumpToVoucher,
    busy,
  } = useWorkbench();
  const [severityFilter, setSeverityFilter] = useState<"All" | "Error" | "Warning" | "Info">("All");

  const openWarningsCount = useMemo(
    () => issues.filter((i) => i.severity === "Warning" && i.resolution_status === "Open").length,
    [issues]
  );
  const unbalancedIds = useMemo(
    () =>
      issues
        .filter((i) => i.code === "VAL_BAL_UNBALANCED" && i.resolution_status === "Open" && i.voucher_id)
        .map((i) => i.voucher_id as string),
    [issues]
  );

  const filtered = useMemo(() => {
    return issues.filter((i) => {
      if (severityFilter !== "All" && i.severity !== severityFilter) return false;
      if (searchQuery.trim()) {
        const q = searchQuery.toLowerCase();
        return (
          i.code.toLowerCase().includes(q) ||
          i.message.toLowerCase().includes(q) ||
          i.field_path.toLowerCase().includes(q)
        );
      }
      return true;
    });
  }, [issues, severityFilter, searchQuery]);

  const columns = useMemo<ColumnDef<ValidationIssueDto, unknown>[]>(
    () => [
      {
        accessorKey: "severity",
        header: "Severity",
        cell: (info) => {
          const s = String(info.getValue());
          const cls = s === "Error" ? "badge-err" : s === "Warning" ? "badge-warn" : "badge-neutral";
          return <span className={`badge ${cls}`}>{s}</span>;
        },
      },
      {
        accessorKey: "code",
        header: "Code",
        cell: (info) => <span className="mono">{String(info.getValue())}</span>,
      },
      { accessorKey: "message", header: "Issue & Suggested Action" },
      {
        id: "location",
        header: "Location",
        cell: (info) => (
          <span className="mono">
            {info.row.original.cell_ref ?? info.row.original.field_path}
          </span>
        ),
      },
      {
        accessorKey: "resolution_status",
        header: "Status",
        cell: (info) => <span className="badge badge-neutral">{String(info.getValue())}</span>,
      },
      {
        id: "actions",
        header: "Actions",
        cell: (info) => {
          const item = info.row.original;
          return (
            <div style={{ display: "flex", gap: 6 }}>
              {item.voucher_id && (
                <button
                  type="button"
                  className="btn-outline-sm"
                  onClick={() => jumpToVoucher(item.voucher_id!)}
                >
                  <ArrowUpRight size={12} /> Inspect
                </button>
              )}
              {item.severity === "Warning" && item.resolution_status === "Open" && (
                <button
                  type="button"
                  className="btn-outline-sm"
                  disabled={busy}
                  onClick={() => void resolveIssue(item.id, "AcknowledgedWarning", "Operator acknowledged warning")}
                >
                  <Check size={12} /> Acknowledge
                </button>
              )}
            </div>
          );
        },
      },
    ],
    [busy, jumpToVoucher, resolveIssue]
  );

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-md)" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12 }}>
        <div>
          <h1 style={{ margin: 0, fontSize: 24, fontWeight: 700 }}>Validation Centre</h1>
          <p style={{ margin: "4px 0 0", color: "var(--color-ink-muted)" }}>
            Blocking errors prevent batch approval; warnings require audited acknowledgement.
          </p>
        </div>
        <div style={{ display: "flex", flexWrap: "wrap", gap: 8, alignItems: "center" }}>
          <button
            type="button"
            className="btn-outline-sm"
            disabled={busy || openWarningsCount === 0}
            onClick={() => void bulkAcknowledgeWarnings(null)}
          >
            <Check size={12} /> Acknowledge All Open Warnings ({openWarningsCount})
          </button>
          {unbalancedIds.length > 0 && (
            <button
              type="button"
              className="btn-continue"
              disabled={busy}
              onClick={() =>
                void bulkEditVouchers(
                  unbalancedIds,
                  { kind: "ApplyRoundOff", ledger_name: "Round Off", max_tolerance: "1.00" },
                  "Auto Round-Off Unbalanced"
                )
              }
            >
              <Scale size={12} /> Auto Round-Off Unbalanced (≤ ₹1.00)
            </button>
          )}
          <div className="toggle-tabs" role="tablist" aria-label="Filter issues by severity">
            {(["All", "Error", "Warning", "Info"] as const).map((sev) => (
              <button
                key={sev}
                type="button"
                role="tab"
                aria-selected={severityFilter === sev}
                className={`toggle-tab ${severityFilter === sev ? "active" : ""}`}
                onClick={() => setSeverityFilter(sev)}
              >
                {sev}
              </button>
            ))}
          </div>
        </div>
      </div>

      <VirtualTable
        data={filtered}
        columns={columns}
        height={480}
        getRowId={(i) => i.id}
        emptyText="No validation issues matching current filter."
      />
    </div>
  );
};

export const MasterDataScreen: React.FC<{ searchQuery: string }> = ({ searchQuery }) => {
  const {
    masters,
    masterSuggestions,
    importMastersCsv,
    analyzeMasters,
    approveMasterMapping,
    busy,
  } = useWorkbench();

  const [csvPath, setCsvPath] = useState("");
  const [parentMap, setParentMap] = useState<Record<string, string>>({});

  const handleBrowseCsv = async () => {
    if (isTauriRuntime()) {
      const picked = await open({
        multiple: false,
        filters: [{ name: "Master CSV", extensions: ["csv"] }],
      });
      if (typeof picked === "string") {
        setCsvPath(picked);
        await importMastersCsv(picked);
      }
    }
  };

  const filteredMasters = useMemo(() => {
    if (!searchQuery.trim()) return masters;
    const q = searchQuery.toLowerCase();
    return masters.filter((m) => m.name.toLowerCase().includes(q));
  }, [masters, searchQuery]);

  const masterCols = useMemo<ColumnDef<MasterDto, unknown>[]>(
    () => [
      { accessorKey: "kind", header: "Kind" },
      { accessorKey: "name", header: "Master Name" },
      { accessorKey: "parent_name", header: "Parent Group" },
      {
        accessorKey: "source",
        header: "Source",
        cell: (i) => <span className="badge badge-neutral">{String(i.getValue())}</span>,
      },
    ],
    []
  );

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-lg)" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12 }}>
        <div>
          <h1 style={{ margin: 0, fontSize: 24, fontWeight: 700 }}>Master-Data Manager</h1>
          <p style={{ margin: "4px 0 0", color: "var(--color-ink-muted)" }}>
            Advisory fuzzy matching only — never silently merges or auto-creates masters without explicit approval.
          </p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          {isTauriRuntime() && (
            <button type="button" className="btn-outline-sm" onClick={() => void handleBrowseCsv()} disabled={busy}>
              <Upload size={12} /> Import Masters CSV…
            </button>
          )}
          <button type="button" className="btn-continue" onClick={() => void analyzeMasters()} disabled={busy}>
            Analyze Job Ledgers
          </button>
        </div>
      </div>

      <form
        className="card-surface"
        style={{ display: "flex", gap: 10 }}
        onSubmit={(e) => {
          e.preventDefault();
          if (csvPath.trim()) void importMastersCsv(csvPath.trim());
        }}
      >
        <input
          className="field-input"
          style={{ flex: 1 }}
          value={csvPath}
          onChange={(e) => setCsvPath(e.target.value)}
          placeholder="/path/to/masters.csv (columns: kind,name,parent_name)"
          aria-label="Masters CSV path"
        />
        <button type="submit" className="btn-outline-sm" disabled={busy || !csvPath.trim()}>
          Load CSV
        </button>
      </form>

      {masterSuggestions.length > 0 && (
        <div className="card-surface" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>Ledger Match Review</h2>
          <div className="data-table-wrap">
            <table className="data-table">
              <thead>
                <tr>
                  <th>Source Ledger</th>
                  <th>Match Outcome</th>
                  <th>Advisory Candidate / Parent Proposal</th>
                  <th>Approval Action</th>
                </tr>
              </thead>
              <tbody>
                {masterSuggestions.map((s) => {
                  const top = s.candidates[0];
                  const cls =
                    s.outcome === "Exact"
                      ? "badge-ok"
                      : s.outcome === "FuzzyCandidates"
                      ? "badge-warn"
                      : "badge-err";
                  return (
                    <tr key={s.source_ledger_name}>
                      <td><strong>{s.source_ledger_name}</strong></td>
                      <td><span className={`badge ${cls}`}>{s.outcome}</span></td>
                      <td>
                        {top ? (
                          <span>
                            {top.master_name} ({(top.score_bps / 100).toFixed(1)}%)
                          </span>
                        ) : (
                          <input
                            className="field-input"
                            placeholder="Parent Group (e.g., Sundry Debtors)"
                            value={parentMap[s.source_ledger_name] ?? ""}
                            onChange={(e) =>
                              setParentMap({ ...parentMap, [s.source_ledger_name]: e.target.value })
                            }
                          />
                        )}
                      </td>
                      <td>
                        {s.outcome === "FuzzyCandidates" && top && (
                          <button
                            type="button"
                            className="btn-outline-sm"
                            disabled={busy}
                            onClick={() =>
                              void approveMasterMapping(
                                s.source_ledger_name,
                                top.master_name,
                                top.master_id,
                                null
                              )
                            }
                          >
                            Approve Match
                          </button>
                        )}
                        {s.outcome === "Missing" && (
                          <button
                            type="button"
                            className="btn-outline-sm"
                            disabled={busy || !(parentMap[s.source_ledger_name] ?? "").trim()}
                            onClick={() =>
                              void approveMasterMapping(
                                s.source_ledger_name,
                                s.source_ledger_name,
                                null,
                                parentMap[s.source_ledger_name].trim()
                              )
                            }
                          >
                            Propose Creation
                          </button>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </div>
      )}

      <VirtualTable
        data={filteredMasters}
        columns={masterCols}
        height={320}
        getRowId={(m) => m.id}
        emptyText="No company masters loaded yet. Fetch from Tally in Connections or import a CSV."
      />
    </div>
  );
};
