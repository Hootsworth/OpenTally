import React, { useEffect, useMemo, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { ColumnDef } from "@tanstack/react-table";
import { FileUp, Play, Save, Sparkles, Upload } from "lucide-react";
import { isTauriRuntime } from "../api/tauri";
import { VirtualTable } from "../components/VirtualTable";
import { useWorkbench } from "../store/workbench";
import type { PresetMatchDto, SourceRowDto } from "../types/ipc";

const TARGET_FIELDS = [
  "VoucherType",
  "VoucherDate",
  "VoucherNumber",
  "Reference",
  "PartyLedger",
  "LedgerName",
  "DebitAmount",
  "CreditAmount",
  "Amount",
  "DrCrIndicator",
  "Narration",
  "BillName",
  "BillType",
  "BillCreditPeriod",
  "CostCentre",
  "CostCategory",
  "TaxableAmount",
  "CgstAmount",
  "SgstAmount",
  "IgstAmount",
  "CessAmount",
  "HsnSac",
  "PartyGstin",
  "PlaceOfSupply",
  "ReverseCharge",
  "OriginalInvoiceNumber",
  "OriginalInvoiceDate",
  "StockItemName",
  "UnitName",
  "Quantity",
  "Rate",
  "DiscountPercent",
  "BatchName",
  "MfgDate",
  "ExpiryDate",
  "GodownName",
  "RunningBalance",
];

export const ImportStudioScreen: React.FC = () => {
  const {
    inspection,
    selectedWorksheetId,
    headerRow1based,
    ingestionResult,
    inspectSourceFile,
    selectWorksheet,
    ingestSelectedWorksheet,
    setScreen,
    busy,
  } = useWorkbench();

  const [manualPath, setManualPath] = useState("");

  const handleBrowse = async () => {
    if (isTauriRuntime()) {
      const picked = await open({
        multiple: false,
        filters: [{ name: "Spreadsheets", extensions: ["xlsx", "xls", "csv", "ods"] }],
      });
      if (typeof picked === "string") {
        setManualPath(picked);
        await inspectSourceFile(picked);
      }
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-lg)" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12 }}>
        <div>
          <h1 style={{ margin: 0, fontSize: 24, fontWeight: 700 }}>Import Studio</h1>
          <p style={{ margin: "4px 0 0", color: "var(--color-ink-muted)" }}>
            Inspect XLSX, XLS, CSV, or ODS workbooks safely. Formulas are never executed; blank &amp; malformed rows are reported explicitly.
          </p>
        </div>
        {isTauriRuntime() && (
          <button type="button" className="btn-primary" onClick={() => void handleBrowse()} disabled={busy}>
            <FileUp size={16} /> Choose Spreadsheet…
          </button>
        )}
      </div>

      <form
        className="card-surface"
        onSubmit={(e) => {
          e.preventDefault();
          if (manualPath.trim()) void inspectSourceFile(manualPath.trim());
        }}
        style={{ display: "flex", gap: "var(--space-sm)", alignItems: "center", flexWrap: "wrap" }}
      >
        <input
          className="field-input"
          style={{ flex: 1, minWidth: 320 }}
          value={manualPath}
          onChange={(e) => setManualPath(e.target.value)}
          placeholder="/path/to/accounting_export.xlsx"
          aria-label="Source spreadsheet path"
        />
        <button type="submit" className="btn-continue" disabled={busy || !manualPath.trim()}>
          Inspect Workbook
        </button>
      </form>

      {inspection && (
        <div className="card-surface" style={{ display: "flex", flexDirection: "column", gap: "var(--space-md)" }}>
          <div style={{ display: "flex", justifyContent: "space-between", flexWrap: "wrap", gap: 12 }}>
            <div>
              <strong>{inspection.file_name}</strong>{" "}
              <span className="badge badge-neutral">{inspection.format}</span>
              <div className="mono" style={{ color: "var(--color-ink-muted)", marginTop: 4 }}>
                SHA-256: {inspection.sha256} · {inspection.byte_size} bytes
              </div>
            </div>
            <button
              type="button"
              className="btn-primary"
              onClick={() => void ingestSelectedWorksheet()}
              disabled={busy || !selectedWorksheetId}
            >
              Ingest Selected Worksheet
            </button>
          </div>

          <div className="data-table-wrap">
            <table className="data-table">
              <thead>
                <tr>
                  <th>Select</th>
                  <th>Worksheet</th>
                  <th>Rows × Cols</th>
                  <th>Header Row</th>
                  <th>Preview Headers</th>
                </tr>
              </thead>
              <tbody>
                {inspection.worksheets.map((w) => {
                  const selected = w.id === selectedWorksheetId;
                  return (
                    <tr key={w.id}>
                      <td>
                        <input
                          type="radio"
                          name="worksheet"
                          checked={selected}
                          onChange={() => selectWorksheet(w.id, w.detected_header_row)}
                          aria-label={`Select worksheet ${w.sheet_name}`}
                        />
                      </td>
                      <td>{w.sheet_name}</td>
                      <td className="tabular-nums">
                        {w.total_rows} × {w.total_cols}
                      </td>
                      <td>
                        {selected ? (
                          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                            <input
                              type="number"
                              min={1}
                              className="field-input"
                              style={{ width: 76 }}
                              value={headerRow1based ?? ""}
                              disabled={headerRow1based === null}
                              onChange={(e) =>
                                selectWorksheet(
                                  w.id,
                                  e.target.value ? Math.max(1, Number(e.target.value)) : null
                                )
                              }
                            />
                            <label style={{ fontSize: 12, display: "flex", alignItems: "center", gap: 4 }}>
                              <input
                                type="checkbox"
                                checked={headerRow1based === null}
                                onChange={(e) =>
                                  selectWorksheet(w.id, e.target.checked ? null : w.detected_header_row ?? 1)
                                }
                              />
                              Headerless
                            </label>
                          </div>
                        ) : (
                          w.detected_header_row ?? "Headerless"
                        )}
                      </td>
                      <td style={{ color: "var(--color-ink-muted)", fontSize: 12 }}>
                        {w.preview_headers.slice(0, 8).join(" · ")}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {ingestionResult && (
        <div className="card-surface" style={{ display: "flex", flexDirection: "column", gap: "var(--space-sm)" }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>Ingestion Report</h2>
            <button type="button" className="btn-continue" onClick={() => setScreen("mapping")}>
              Proceed to Column Mapping
            </button>
          </div>
          <div style={{ display: "flex", gap: 12, flexWrap: "wrap" }}>
            <span className="badge badge-ok">Data Rows: {ingestionResult.data_rows}</span>
            <span className="badge badge-neutral">Blank Rows: {ingestionResult.blank_rows}</span>
            <span className={`badge ${ingestionResult.malformed_rows > 0 ? "badge-err" : "badge-neutral"}`}>
              Malformed: {ingestionResult.malformed_rows}
            </span>
            <span className="badge badge-neutral">Formula Cells: {ingestionResult.formula_cells}</span>
            {ingestionResult.formula_no_cache_cells > 0 && (
              <span className="badge badge-warn">
                Uncached Formulas: {ingestionResult.formula_no_cache_cells}
              </span>
            )}
          </div>
          {ingestionResult.diagnostics.length > 0 && (
            <div className="card-soft">
              <strong style={{ fontSize: 12 }}>Reported Cell Diagnostics (first 25):</strong>
              <ul style={{ margin: "6px 0 0", paddingLeft: 18, fontSize: 12 }}>
                {ingestionResult.diagnostics.slice(0, 25).map((d, idx) => (
                  <li key={idx}>
                    <span className="mono">{d.a1_ref}</span> [{d.code}]: {d.message}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </div>
      )}
    </div>
  );
};

export const MappingScreen: React.FC = () => {
  const {
    inspection,
    selectedWorksheetId,
    headerRow1based,
    templates,
    presets,
    balanceDiscrepancies,
    loadPresets,
    setNarrationRules,
    verifyBankRunningBalance,
    importPortableTemplate,
    exportPortableTemplate,
    saveAndRunMapping,
    setScreen,
    busy,
  } = useWorkbench();

  const sheet = inspection?.worksheets.find((w) => w.id === selectedWorksheetId);
  const headers = sheet?.preview_headers ?? [];

  const [templateName, setTemplateName] = useState("Standard Voucher Template");
  const [dateLocale, setDateLocale] = useState("Dmy");
  const [numberLocale, setNumberLocale] = useState("DotDecimal");
  const [defaultVoucherType, setDefaultVoucherType] = useState("Sales");
  const [groupingStrategy, setGroupingStrategy] = useState("CompositeKey");
  const [colMap, setColMap] = useState<Record<number, string>>({});
  const [selectedPresetId, setSelectedPresetId] = useState<string>("");

  useEffect(() => {
    void loadPresets(headers.length > 0 ? headers : null);
  }, [headers, loadPresets]);

  const applyPresetMatch = (m: PresetMatchDto) => {
    setTemplateName(m.preset.name);
    setDateLocale(m.preset.date_locale);
    setNumberLocale(m.preset.number_locale);
    if (m.preset.default_voucher_type) setDefaultVoucherType(m.preset.default_voucher_type);
    setGroupingStrategy(m.preset.grouping_strategy);
    const next: Record<number, string> = {};
    for (const [colIdx, target] of m.matched_columns) {
      next[colIdx] = target;
    }
    setColMap(next);
    if (m.preset.narration_rules.length > 0) {
      setNarrationRules(m.preset.narration_rules);
    }
  };

  const handleImportPortable = async () => {
    if (!isTauriRuntime()) return;
    const picked = await open({
      multiple: false,
      filters: [{ name: "openTally Template", extensions: ["json"] }],
    });
    if (typeof picked === "string") {
      const specJson = await importPortableTemplate(picked);
      if (specJson) applyTemplateJson(specJson);
    }
  };

  const handleExportPortable = async () => {
    if (!isTauriRuntime()) return;
    const dest = await save({
      defaultPath: `${templateName.toLowerCase().replace(/\s+/g, "-")}.opentally-template.json`,
      filters: [{ name: "openTally Template", extensions: ["json"] }],
    });
    if (typeof dest === "string") {
      const fieldMappings = Object.entries(colMap)
        .filter(([, target]) => Boolean(target))
        .map(([idxStr, target]) => ({
          target,
          source: { Column: { col_index: Number(idxStr), col_name: headers[Number(idxStr)] ?? `Col_${Number(idxStr) + 1}` } },
          transforms: [],
          default_value: null,
          required: ["VoucherDate", "LedgerName"].includes(target),
        }));
      await exportPortableTemplate({
        name: templateName,
        description: "Exported from openTally Mapping Studio",
        category: "Custom",
        specJson: JSON.stringify({
          worksheet_name: sheet?.sheet_name ?? "Sheet1",
          header_row_1based: headerRow1based,
          headerless: headerRow1based === null,
          date_locale: dateLocale,
          number_locale: numberLocale,
          default_currency: "INR",
          default_voucher_type: defaultVoucherType || null,
          voucher_type_rules: [],
          field_mappings: fieldMappings,
          grouping_strategy: groupingStrategy,
          grouping_keys: ["VoucherType", "VoucherDate", "PartyLedger", "VoucherNumber"],
        }),
        destPath: dest,
      });
    }
  };

  const debitCol = Object.entries(colMap).find(([, t]) => t === "DebitAmount")?.[0];
  const creditCol = Object.entries(colMap).find(([, t]) => t === "CreditAmount")?.[0];
  const balanceCol = Object.entries(colMap).find(([, t]) => t === "RunningBalance")?.[0];

  const applyTemplateJson = (specJson: string) => {
    try {
      const parsed = JSON.parse(specJson) as {
        date_locale?: string;
        number_locale?: string;
        default_voucher_type?: string | null;
        grouping_strategy?: string;
        field_mappings?: Array<{ target: string; source: { Column?: { col_index: number } } }>;
      };
      if (parsed.date_locale) setDateLocale(parsed.date_locale);
      if (parsed.number_locale) setNumberLocale(parsed.number_locale);
      if (parsed.default_voucher_type) setDefaultVoucherType(parsed.default_voucher_type);
      if (parsed.grouping_strategy) setGroupingStrategy(parsed.grouping_strategy);
      const next: Record<number, string> = {};
      for (const fm of parsed.field_mappings ?? []) {
        const idx = fm.source?.Column?.col_index;
        if (typeof idx === "number") next[idx] = fm.target;
      }
      setColMap(next);
    } catch {
      // Ignore malformed stored template
    }
  };

  const handleRun = async () => {
    const fieldMappings = Object.entries(colMap)
      .filter(([, target]) => Boolean(target))
      .map(([idxStr, target]) => {
        const colIdx = Number(idxStr);
        return {
          target,
          col_index: colIdx,
          col_name: headers[colIdx] ?? `Col_${colIdx + 1}`,
          required: ["VoucherDate", "LedgerName"].includes(target),
        };
      });

    await saveAndRunMapping({
      name: templateName,
      dateLocale,
      numberLocale,
      defaultVoucherType: defaultVoucherType || null,
      groupingStrategy,
      fieldMappings,
    });
    setScreen("vouchers");
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-lg)" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12 }}>
        <div>
          <h1 style={{ margin: 0, fontSize: 24, fontWeight: 700 }}>Worksheet &amp; Column Mapping</h1>
          <p style={{ margin: "4px 0 0", color: "var(--color-ink-muted)" }}>
            Map spreadsheet columns to canonical accounting fields and save versioned templates.
          </p>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <button
            type="button"
            className="btn-outline-sm"
            disabled={busy || !isTauriRuntime()}
            onClick={() => void handleImportPortable()}
          >
            <Upload size={12} /> Import .opentally-template.json
          </button>
          <button
            type="button"
            className="btn-outline-sm"
            disabled={busy || !isTauriRuntime() || Object.values(colMap).filter(Boolean).length === 0}
            onClick={() => void handleExportPortable()}
          >
            <Save size={12} /> Export Template
          </button>
          <button
            type="button"
            className="btn-primary"
            disabled={busy || headers.length === 0 || Object.values(colMap).filter(Boolean).length === 0}
            onClick={() => void handleRun()}
          >
            <Play size={16} /> Save Template &amp; Run Pipeline
          </button>
        </div>
      </div>

      {/* Bank & Platform Presets (v0.6.0) */}
      <div className="card-surface" style={{ display: "flex", flexWrap: "wrap", gap: 10, alignItems: "center", justifyContent: "space-between" }}>
        <div style={{ display: "flex", flexWrap: "wrap", gap: 10, alignItems: "center" }}>
          <span className="badge badge-plum"><Sparkles size={11} style={{ marginRight: 4 }} /> Presets</span>
          <select
            className="select-dropdown"
            aria-label="Bank or platform preset"
            value={selectedPresetId}
            onChange={(e) => setSelectedPresetId(e.target.value)}
          >
            <option value="">Select Indian bank, marketplace, or billing preset…</option>
            {presets.map((m) => (
              <option key={m.preset.id} value={m.preset.id}>
                [{m.preset.category}] {m.preset.name} {m.score_percent > 0 ? `(${m.score_percent}% match)` : ""}
              </option>
            ))}
          </select>
          <button
            type="button"
            className="btn-continue"
            disabled={busy || !selectedPresetId}
            onClick={() => {
              const found = presets.find((p) => p.preset.id === selectedPresetId);
              if (found) applyPresetMatch(found);
            }}
          >
            Apply Preset
          </button>
        </div>
        {balanceCol !== undefined && (
          <button
            type="button"
            className="btn-outline-sm"
            disabled={busy || !selectedWorksheetId}
            onClick={() =>
              void verifyBankRunningBalance(
                debitCol !== undefined ? Number(debitCol) : null,
                creditCol !== undefined ? Number(creditCol) : null,
                Number(balanceCol),
                numberLocale
              )
            }
          >
            Verify Bank Running Balance
          </button>
        )}
      </div>

      {balanceDiscrepancies.length > 0 && (
        <div className="card-soft" role="alert" style={{ fontSize: 12 }}>
          <strong>Running Balance Discrepancies ({balanceDiscrepancies.length}):</strong>
          <ul style={{ margin: "6px 0 0", paddingLeft: 18 }}>
            {balanceDiscrepancies.slice(0, 10).map((d) => (
              <li key={d.row_number} className="tabular-nums">
                Row {d.row_number}: Expected {d.expected}, Statement {d.actual} (Diff {d.discrepancy})
              </li>
            ))}
          </ul>
        </div>
      )}

      {/* Template Loader & Locale Controls */}
      <div className="card-surface" style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))", gap: "12px" }}>
        <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, fontWeight: 600 }}>
          Template Name
          <input className="field-input" value={templateName} onChange={(e) => setTemplateName(e.target.value)} />
        </label>
        <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, fontWeight: 600 }}>
          Load Saved Version
          <select
            className="select-dropdown"
            defaultValue=""
            onChange={(e) => {
              const found = templates.find((t) => t.version_id === e.target.value);
              if (found) applyTemplateJson(found.spec_json);
            }}
          >
            <option value="">Select saved template…</option>
            {templates.map((t) => (
              <option key={t.version_id} value={t.version_id}>
                {t.name} (v{t.version_number})
              </option>
            ))}
          </select>
        </label>
        <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, fontWeight: 600 }}>
          Date Locale
          <select className="select-dropdown" value={dateLocale} onChange={(e) => setDateLocale(e.target.value)}>
            <option value="Dmy">DD/MM/YYYY (India/UK)</option>
            <option value="Mdy">MM/DD/YYYY (US)</option>
            <option value="IsoFirst">YYYY-MM-DD (ISO)</option>
          </select>
        </label>
        <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, fontWeight: 600 }}>
          Number Locale
          <select className="select-dropdown" value={numberLocale} onChange={(e) => setNumberLocale(e.target.value)}>
            <option value="DotDecimal">1,23,456.78 (Dot decimal)</option>
            <option value="CommaDecimal">123.456,78 (Comma decimal)</option>
          </select>
        </label>
        <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, fontWeight: 600 }}>
          Default Voucher Type
          <select className="select-dropdown" value={defaultVoucherType} onChange={(e) => setDefaultVoucherType(e.target.value)}>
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
        <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, fontWeight: 600 }}>
          Grouping Strategy
          <select className="select-dropdown" value={groupingStrategy} onChange={(e) => setGroupingStrategy(e.target.value)}>
            <option value="CompositeKey">Composite Key (Type+Date+Party+No)</option>
            <option value="ExactKey">Exact Key (Voucher No)</option>
            <option value="Sequential">Sequential (Anchor Header)</option>
            <option value="ManualPerRow">Manual (1 Row = 1 Group)</option>
          </select>
        </label>
      </div>

      {/* Column Mapper Table */}
      <div className="card-surface">
        {headers.length === 0 ? (
          <div style={{ color: "var(--color-ink-muted)" }}>
            Inspect and ingest a worksheet in Import Studio first to map its columns.
          </div>
        ) : (
          <div className="data-table-wrap">
            <table className="data-table">
              <thead>
                <tr>
                  <th>Col #</th>
                  <th>Source Header</th>
                  <th>Canonical Target Field</th>
                </tr>
              </thead>
              <tbody>
                {headers.map((hdr, idx) => (
                  <tr key={idx}>
                    <td className="tabular-nums">{idx + 1}</td>
                    <td>{hdr}</td>
                    <td>
                      <select
                        className="select-dropdown"
                        aria-label={`Map column ${hdr}`}
                        value={colMap[idx] ?? ""}
                        onChange={(e) => setColMap({ ...colMap, [idx]: e.target.value })}
                      >
                        <option value="">— Unmapped —</option>
                        {TARGET_FIELDS.map((tf) => (
                          <option key={tf} value={tf}>
                            {tf}
                          </option>
                        ))}
                      </select>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
        <div style={{ marginTop: 12, fontSize: 12, color: "var(--color-ink-muted)", display: "flex", alignItems: "center", gap: 6 }}>
          <Save size={12} /> Saved template versions are immutable once linked to an import job.
        </div>
      </div>
    </div>
  );
};

export const SourcePreviewScreen: React.FC<{ searchQuery: string }> = ({ searchQuery }) => {
  const { inspection, selectedWorksheetId, sourceRows, loadSourceRows } = useWorkbench();
  const sheet = inspection?.worksheets.find((w) => w.id === selectedWorksheetId);
  const headers = sheet?.preview_headers ?? [];

  const filtered = useMemo(() => {
    if (!searchQuery.trim()) return sourceRows;
    const q = searchQuery.toLowerCase();
    return sourceRows.filter((r) => r.cells.some((c) => c.toLowerCase().includes(q)));
  }, [sourceRows, searchQuery]);

  const columns = useMemo<ColumnDef<SourceRowDto, unknown>[]>(() => {
    const base: ColumnDef<SourceRowDto, unknown>[] = [
      { accessorKey: "row_number", header: "Row" },
      {
        accessorKey: "status",
        header: "Status",
        cell: (info) => <span className="badge badge-neutral">{String(info.getValue())}</span>,
      },
    ];
    headers.forEach((h, i) => {
      base.push({
        id: `col_${i}`,
        header: h,
        cell: (info) => info.row.original.cells[i] ?? "",
      });
    });
    return base;
  }, [headers]);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-md)" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h1 style={{ margin: 0, fontSize: 24, fontWeight: 700 }}>Source Preview</h1>
          <p style={{ margin: "4px 0 0", color: "var(--color-ink-muted)" }}>
            Virtualised source worksheet preview preserving row status and cell diagnostics.
          </p>
        </div>
        <button
          type="button"
          className="btn-outline-sm"
          onClick={() => void loadSourceRows(0, 500)}
          disabled={!selectedWorksheetId}
        >
          Refresh Rows
        </button>
      </div>

      <VirtualTable
        data={filtered}
        columns={columns}
        height={520}
        getRowId={(r) => r.id}
        emptyText="No source rows loaded. Ingest a worksheet in Import Studio."
      />
    </div>
  );
};
