import React, { useState } from "react";
import { Check, ArrowRight } from "lucide-react";
import { useWorkbench } from "../store/workbench";

export const DashboardScreen: React.FC = () => {
  const {
    workspaces,
    activeWorkspaceId,
    companies,
    companySummaries,
    activeCompanyId,
    batches,
    vouchers,
    issues,
    createWorkspace,
    createCompany,
    selectCompany,
    loadCompanySummaries,
    setScreen,
    selectBatch,
    busy,
  } = useWorkbench();

  const [wsName, setWsName] = useState("");
  const [wsDesc, setWsDesc] = useState("");
  const [coDisplay, setCoDisplay] = useState("");
  const [coTally, setCoTally] = useState("");
  const [currency, setCurrency] = useState("INR");
  const [fyStart, setFyStart] = useState("2025-04-01");
  const [fyEnd, setFyEnd] = useState("2026-03-31");

  const openErrors = issues.filter((i) => i.severity === "Error" && i.resolution_status === "Open").length;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-lg)" }}>
      {/* Single page headline + primary ink pill CTA */}
      <section
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "flex-end",
          flexWrap: "wrap",
          gap: "var(--space-md)",
          paddingBottom: "var(--space-md)",
          borderBottom: "1px solid var(--color-hairline)",
        }}
      >
        <div>
          <h1 style={{ margin: 0, fontSize: 24, fontWeight: 700, lineHeight: "29px" }}>
            Accounting Preparation <span style={{ color: "var(--color-accent)" }}>Workbench</span>
          </h1>
          <p style={{ margin: "6px 0 0", color: "var(--color-ink-muted)", fontSize: 16 }}>
            Local-first spreadsheet ingestion, decimal-safe voucher grouping, validation, and reconciled Tally interchange.
          </p>
        </div>
        <button
          type="button"
          className="btn-primary"
          onClick={() => setScreen("import-studio")}
          disabled={!activeWorkspaceId || !activeCompanyId}
        >
          Start File Import <ArrowRight size={16} />
        </button>
      </section>

      {!activeWorkspaceId && (
        <section
          className="card-surface"
          aria-label="Guided onboarding"
          style={{ borderLeft: "4px solid var(--color-accent)" }}
        >
          <div style={{ display: "flex", justifyContent: "space-between", gap: "var(--space-md)", flexWrap: "wrap" }}>
            <div>
              <div style={{ fontSize: 12, fontWeight: 700, color: "var(--color-ink-soft)" }}>GET STARTED SAFELY</div>
              <h2 style={{ margin: "4px 0 6px", fontSize: 18 }}>Your first reconciled Tally export</h2>
              <p style={{ margin: 0, color: "var(--color-ink-muted)", maxWidth: 700 }}>
                Create a local workspace and company profile, then import a copy of your spreadsheet. Review validation results before you export or post anything to Tally.
              </p>
            </div>
          </div>
          <ol style={{ margin: "14px 0 0", paddingLeft: 20, display: "grid", gap: 7, color: "var(--color-ink-muted)", fontSize: 13 }}>
            <li>Create a workspace below; all working data stays on this device.</li>
            <li>Configure the target company and Tally release profile.</li>
            <li>Import a copied spreadsheet, map fields, group and validate vouchers.</li>
            <li>Export first; use direct posting only with a controlled Tally company and review reconciliation.</li>
          </ol>
        </section>
      )}

      {/* Pipeline Status Checklist */}
      <section style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))", gap: "var(--space-md)" }}>
        <div className="card-surface">
          <div style={{ fontSize: 12, fontWeight: 700, color: "var(--color-ink-soft)" }}>WORKSPACES</div>
          <div className="tabular-nums" style={{ fontSize: 32, fontWeight: 700, color: "var(--color-ink)", marginTop: 6 }}>
            {workspaces.length}
          </div>
          <div style={{ fontSize: 12, color: "var(--color-ink-muted)", marginTop: 4 }}>
            {activeWorkspaceId ? "Active workspace selected" : "Create a workspace below"}
          </div>
        </div>

        <div className="card-surface">
          <div style={{ fontSize: 12, fontWeight: 700, color: "var(--color-ink-soft)" }}>COMPANIES</div>
          <div className="tabular-nums" style={{ fontSize: 32, fontWeight: 700, color: "var(--color-ink)", marginTop: 6 }}>
            {companies.length}
          </div>
          <div style={{ fontSize: 12, color: "var(--color-ink-muted)", marginTop: 4 }}>
            {activeCompanyId ? "Target company ready" : "Configure Tally company profile"}
          </div>
        </div>

        <div className="card-surface">
          <div style={{ fontSize: 12, fontWeight: 700, color: "var(--color-ink-soft)" }}>CURRENT JOB VOUCHERS</div>
          <div className="tabular-nums" style={{ fontSize: 32, fontWeight: 700, color: "var(--color-ink)", marginTop: 6 }}>
            {vouchers.length}
          </div>
          <div style={{ fontSize: 12, color: openErrors > 0 ? "var(--color-accent)" : "var(--color-ink-muted)", marginTop: 4 }}>
            {openErrors > 0 ? `${openErrors} blocking error(s) open` : "No open blocking errors"}
          </div>
        </div>

        <div className="card-surface">
          <div style={{ fontSize: 12, fontWeight: 700, color: "var(--color-ink-soft)" }}>BATCHES</div>
          <div className="tabular-nums" style={{ fontSize: 32, fontWeight: 700, color: "var(--color-ink)", marginTop: 6 }}>
            {batches.length}
          </div>
          <div style={{ fontSize: 12, color: "var(--color-ink-muted)", marginTop: 4 }}>
            Audited SQLite history
          </div>
        </div>
      </section>

      {/* Setup Forms */}
      <section style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(360px, 1fr))", gap: "var(--space-lg)" }}>
        <form
          className="card-surface"
          onSubmit={(e) => {
            e.preventDefault();
            if (wsName.trim()) {
              void createWorkspace(wsName, wsDesc);
              setWsName("");
              setWsDesc("");
            }
          }}
        >
          <h2 style={{ margin: "0 0 12px", fontSize: 16, fontWeight: 700 }}>1. Create Local Workspace</h2>
          <div style={{ display: "flex", flexDirection: "column", gap: "10px" }}>
            <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, fontWeight: 600 }}>
              Workspace Name
              <input
                className="field-input"
                value={wsName}
                onChange={(e) => setWsName(e.target.value)}
                placeholder="e.g., FY26 Client Imports"
                required
              />
            </label>
            <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, fontWeight: 600 }}>
              Description
              <input
                className="field-input"
                value={wsDesc}
                onChange={(e) => setWsDesc(e.target.value)}
                placeholder="Local accounting preparation workspace"
              />
            </label>
            <div style={{ marginTop: 6 }}>
              <button type="submit" className="btn-continue" disabled={busy || !wsName.trim()}>
                Create Workspace
              </button>
            </div>
          </div>
        </form>

        <form
          className="card-surface"
          onSubmit={(e) => {
            e.preventDefault();
            if (coDisplay.trim() && coTally.trim()) {
              void createCompany({
                displayName: coDisplay,
                tallyCompanyName: coTally,
                defaultCurrency: currency,
                currencyScale: 2,
                fiscalYearStart: fyStart || null,
                fiscalYearEnd: fyEnd || null,
              });
              setCoDisplay("");
              setCoTally("");
            }
          }}
        >
          <h2 style={{ margin: "0 0 12px", fontSize: 16, fontWeight: 700 }}>2. Configure Target Company Profile</h2>
          <div style={{ display: "flex", flexDirection: "column", gap: "10px" }}>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "10px" }}>
              <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, fontWeight: 600 }}>
                Display Name
                <input
                  className="field-input"
                  value={coDisplay}
                  onChange={(e) => setCoDisplay(e.target.value)}
                  placeholder="Acme Traders"
                  required
                />
              </label>
              <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, fontWeight: 600 }}>
                Exact Tally Company (SVCURRENTCOMPANY)
                <input
                  className="field-input"
                  value={coTally}
                  onChange={(e) => setCoTally(e.target.value)}
                  placeholder="Acme Traders Pvt Ltd (FY25-26)"
                  required
                />
              </label>
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "100px 1fr 1fr", gap: "10px" }}>
              <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, fontWeight: 600 }}>
                Currency
                <input
                  className="field-input"
                  value={currency}
                  onChange={(e) => setCurrency(e.target.value.toUpperCase())}
                  maxLength={3}
                  required
                />
              </label>
              <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, fontWeight: 600 }}>
                Fiscal Start
                <input className="field-input" type="date" value={fyStart} onChange={(e) => setFyStart(e.target.value)} />
              </label>
              <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, fontWeight: 600 }}>
                Fiscal End
                <input className="field-input" type="date" value={fyEnd} onChange={(e) => setFyEnd(e.target.value)} />
              </label>
            </div>
            <div style={{ marginTop: 6 }}>
              <button
                type="submit"
                className="btn-continue"
                disabled={busy || !activeWorkspaceId || !coDisplay.trim() || !coTally.trim()}
              >
                Save Company Profile
              </button>
            </div>
          </div>
        </form>
      </section>

      {/* Multi-Company Overview */}
      <section className="card-surface">
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 12 }}>
          <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>Multi-Company Overview</h2>
          <button type="button" className="btn-outline-sm" onClick={() => void loadCompanySummaries()}>
            Refresh Companies
          </button>
        </div>
        {companySummaries.length === 0 ? (
          <div style={{ color: "var(--color-ink-muted)", fontSize: 13 }}>
            No company profiles configured yet in this workspace.
          </div>
        ) : (
          <div className="data-table-wrap">
            <table className="data-table">
              <thead>
                <tr>
                  <th>Company</th>
                  <th>Tally Company</th>
                  <th>Currency</th>
                  <th>Fiscal Period</th>
                  <th>Batches</th>
                  <th>Vouchers</th>
                  <th>Masters</th>
                  <th>Switch</th>
                </tr>
              </thead>
              <tbody>
                {companySummaries.map((cs) => {
                  const isCurrent = cs.company_id === activeCompanyId;
                  return (
                    <tr key={cs.company_id}>
                      <td><strong>{cs.display_name}</strong></td>
                      <td>{cs.tally_company_name}</td>
                      <td>{cs.default_currency}</td>
                      <td className="tabular-nums">
                        {cs.fiscal_year_start ?? "—"} → {cs.fiscal_year_end ?? "—"}
                      </td>
                      <td className="tabular-nums">{cs.batch_count}</td>
                      <td className="tabular-nums">{cs.voucher_count}</td>
                      <td className="tabular-nums">{cs.master_count}</td>
                      <td>
                        <button
                          type="button"
                          className={isCurrent ? "badge badge-ok" : "btn-outline-sm"}
                          onClick={() => void selectCompany(cs.company_id)}
                        >
                          {isCurrent ? "Active" : "Switch"}
                        </button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* Recent Batches */}
      <section className="card-surface">
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 12 }}>
          <h2 style={{ margin: 0, fontSize: 16, fontWeight: 700 }}>Recent Batches</h2>
          <button type="button" className="btn-outline-sm" onClick={() => setScreen("batches")}>
            Open Batch Manager
          </button>
        </div>
        {batches.length === 0 ? (
          <div style={{ color: "var(--color-ink-muted)", fontSize: 13 }}>
            No batches created yet. Import a spreadsheet and validate vouchers to create your first batch.
          </div>
        ) : (
          <div className="data-table-wrap">
            <table className="data-table">
              <thead>
                <tr>
                  <th>Batch Name</th>
                  <th>State</th>
                  <th>Vouchers</th>
                  <th>Total Debit</th>
                  <th>Total Credit</th>
                  <th>Action</th>
                </tr>
              </thead>
              <tbody>
                {batches.map((b) => (
                  <tr key={b.id}>
                    <td>{b.name}</td>
                    <td>
                      <span className="badge badge-neutral">{b.state}</span>
                    </td>
                    <td className="tabular-nums">{b.total_vouchers}</td>
                    <td className="tabular-nums">{b.currency} {b.total_debit}</td>
                    <td className="tabular-nums">{b.currency} {b.total_credit}</td>
                    <td>
                      <button
                        type="button"
                        className="btn-outline-sm"
                        onClick={() => {
                          void selectBatch(b.id);
                          setScreen("batches");
                        }}
                      >
                        <Check size={12} /> Open
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </div>
  );
};
