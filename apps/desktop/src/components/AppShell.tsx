import React, { useState } from "react";
import {
  Activity,
  AlertCircle,
  Check,
  Database,
  FileSpreadsheet,
  FolderKanban,
  GitCompare,
  Layers,
  LayoutDashboard,
  Link2,
  PackageCheck,
  Search,
  Settings,
  SlidersHorizontal,
  Table2,
  Users,
  X,
} from "lucide-react";
import { isTauriRuntime } from "../api/tauri";
import { useWorkbench, type ScreenId } from "../store/workbench";

interface NavItem {
  id: ScreenId;
  label: string;
  stage: "Prepare" | "Review" | "Deliver";
  icon: React.ReactNode;
}

const NAV_ITEMS: NavItem[] = [
  { id: "dashboard", label: "Dashboard", stage: "Prepare", icon: <LayoutDashboard size={14} /> },
  { id: "import-studio", label: "Import Studio", stage: "Prepare", icon: <FileSpreadsheet size={14} /> },
  { id: "mapping", label: "Column Mapping", stage: "Prepare", icon: <SlidersHorizontal size={14} /> },
  { id: "source-preview", label: "Source Preview", stage: "Prepare", icon: <Table2 size={14} /> },
  { id: "grouping", label: "Grouping", stage: "Review", icon: <Layers size={14} /> },
  { id: "vouchers", label: "Vouchers", stage: "Review", icon: <FolderKanban size={14} /> },
  { id: "validation", label: "Validation", stage: "Review", icon: <AlertCircle size={14} /> },
  { id: "masters", label: "Masters", stage: "Review", icon: <Users size={14} /> },
  { id: "batches", label: "Batches", stage: "Deliver", icon: <PackageCheck size={14} /> },
  { id: "posting", label: "Posting Monitor", stage: "Deliver", icon: <Activity size={14} /> },
  { id: "reconciliation", label: "Reconciliation", stage: "Deliver", icon: <GitCompare size={14} /> },
  { id: "connections", label: "Connections", stage: "Deliver", icon: <Link2 size={14} /> },
  { id: "settings", label: "Settings & Backup", stage: "Deliver", icon: <Settings size={14} /> },
];

export const AppShell: React.FC<{
  searchQuery: string;
  onSearchChange: (q: string) => void;
  children: React.ReactNode;
}> = ({ searchQuery, onSearchChange, children }) => {
  const {
    activeScreen,
    setScreen,
    workspaces,
    activeWorkspaceId,
    selectWorkspace,
    companies,
    activeCompanyId,
    busy,
    error,
    notice,
    progress,
    cancelActiveOperation,
    clearMessages,
    issues,
  } = useWorkbench();
  const [bannerDismissed, setBannerDismissed] = useState(false);

  const openErrors = issues.filter((i) => i.severity === "Error" && i.resolution_status === "Open").length;

  return (
    <div style={{ display: "flex", flexDirection: "column", minHeight: "100vh", background: "var(--color-canvas)" }}>
      {/* Top Bar (DESIGN.md nav-bar) */}
      <header
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: "var(--space-md)",
          padding: "12px var(--space-lg)",
          borderBottom: "1px solid var(--color-hairline)",
          backgroundColor: "var(--color-canvas)",
          flexWrap: "wrap",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: "var(--space-md)" }}>
          <button
            type="button"
            onClick={() => setScreen("dashboard")}
            style={{
              display: "flex",
              alignItems: "center",
              gap: "8px",
              border: "none",
              background: "transparent",
              cursor: "pointer",
              padding: 0,
            }}
          >
            <span
              style={{
                width: 28,
                height: 28,
                borderRadius: "var(--radius-full)",
                background: "var(--color-primary)",
                color: "var(--color-on-primary)",
                display: "inline-flex",
                alignItems: "center",
                justifyContent: "center",
                fontWeight: 800,
                fontSize: 13,
              }}
            >
              oT
            </span>
            <span style={{ fontSize: 18, fontWeight: 700, color: "var(--color-ink-deep)" }}>
              open<span style={{ color: "var(--color-accent)" }}>Tally</span>
            </span>
          </button>

          <select
            aria-label="Active workspace"
            className="select-dropdown"
            value={activeWorkspaceId ?? ""}
            onChange={(e) => {
              if (e.target.value) void selectWorkspace(e.target.value);
            }}
          >
            {workspaces.length === 0 ? (
              <option value="">No workspace</option>
            ) : (
              workspaces.map((w) => (
                <option key={w.id} value={w.id}>
                  Workspace: {w.name}
                </option>
              ))
            )}
          </select>

          <select
            aria-label="Active company profile"
            className="select-dropdown"
            value={activeCompanyId ?? ""}
            onChange={(e) => useWorkbench.setState({ activeCompanyId: e.target.value || null })}
          >
            {companies.length === 0 ? (
              <option value="">No company configured</option>
            ) : (
              companies.map((c) => (
                <option key={c.id} value={c.id}>
                  Company: {c.display_name} ({c.default_currency})
                </option>
              ))
            )}
          </select>
        </div>

        {/* Search well (DESIGN.md search-input-header) */}
        <div className="search-well" style={{ minWidth: 280, flex: "1 1 320px", maxWidth: 460 }}>
          <input
            id="global-search-input"
            type="search"
            aria-label="Filter current view"
            placeholder="Filter vouchers, ledgers, issues, or rows... ( / )"
            value={searchQuery}
            onChange={(e) => onSearchChange(e.target.value)}
          />
          <button
            type="button"
            className="btn-search"
            aria-label="Clear or apply filter"
            onClick={() => onSearchChange(searchQuery)}
          >
            <Search size={16} />
          </button>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: "var(--space-xs)" }}>
          <span className="badge badge-neutral">
            <Database size={10} style={{ marginRight: 4 }} /> Local SQLite
          </span>
          {busy && <span className="badge badge-plum">Working…</span>}
        </div>
      </header>

      {/* Workflow Stage Navigation */}
      <nav
        aria-label="Workbench screens"
        style={{
          display: "flex",
          alignItems: "center",
          gap: "4px",
          padding: "10px var(--space-lg)",
          borderBottom: "1px solid var(--color-hairline)",
          overflowX: "auto",
          backgroundColor: "var(--color-canvas)",
        }}
      >
        {NAV_ITEMS.map((item) => {
          const active = activeScreen === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => setScreen(item.id)}
              className={`search-tab ${active ? "active" : ""}`}
              aria-current={active ? "page" : undefined}
            >
              {item.icon}
              <span>{item.label}</span>
              {item.id === "validation" && openErrors > 0 && (
                <span className="badge badge-err">{openErrors}</span>
              )}
            </button>
          );
        })}
      </nav>

      {/* Status / Warning Banners */}
      <div style={{ padding: "12px var(--space-lg) 0 var(--space-lg)", display: "flex", flexDirection: "column", gap: "8px" }}>
        {!isTauriRuntime() && !bannerDismissed && (
          <div className="promo-banner" role="status">
            <span>
              Running in standalone browser preview — Tauri IPC commands require launching the desktop shell (<code className="mono">cargo tauri dev</code>).
            </span>
            <button
              type="button"
              className="btn-outline-sm"
              onClick={() => setBannerDismissed(true)}
              aria-label="Dismiss preview notice"
            >
              <X size={12} /> Dismiss
            </button>
          </div>
        )}

        {progress && (
          <div
            role="status"
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 12,
              padding: "10px 16px",
              borderRadius: "var(--radius-full)",
              backgroundColor: "var(--color-surface-tab)",
              border: "1px solid var(--color-hairline)",
            }}
          >
            <span style={{ fontSize: 13, fontWeight: 600 }}>
              {progress.stage}: {progress.message} ({progress.processed}
              {progress.total > 0 ? ` / ${progress.total}` : ""})
            </span>
            <button type="button" className="btn-outline-sm" onClick={() => void cancelActiveOperation()}>
              Cancel
            </button>
          </div>
        )}

        {error && (
          <div
            role="alert"
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              padding: "10px 16px",
              borderRadius: "var(--radius-md)",
              backgroundColor: "var(--color-status-err-bg)",
              border: "1px solid var(--color-status-err-border)",
              color: "var(--color-status-err-fg)",
              fontWeight: 600,
            }}
          >
            <span>{error}</span>
            <button type="button" className="btn-outline-sm" onClick={clearMessages}>
              Close
            </button>
          </div>
        )}

        {notice && !error && (
          <div
            role="status"
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              padding: "10px 16px",
              borderRadius: "var(--radius-full)",
              backgroundColor: "var(--color-surface-tab)",
              border: "1px solid var(--color-hairline)",
              color: "var(--color-ink)",
            }}
          >
            <span style={{ display: "flex", alignItems: "center", gap: "8px" }}>
              <span className="check-bullet">
                <Check size={12} />
              </span>
              {notice}
            </span>
            <button type="button" className="btn-outline-sm" onClick={clearMessages}>
              Dismiss
            </button>
          </div>
        )}
      </div>

      {/* Main Content */}
      <main style={{ flex: 1, padding: "var(--space-lg)", maxWidth: 1440, width: "100%", margin: "0 auto" }}>
        {children}
      </main>
    </div>
  );
};
