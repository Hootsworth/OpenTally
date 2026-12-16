import React, { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { isTauriRuntime } from "./api/tauri";
import { AppShell } from "./components/AppShell";
import { DashboardScreen } from "./screens/DashboardScreen";
import {
  ImportStudioScreen,
  MappingScreen,
  SourcePreviewScreen,
} from "./screens/ImportScreens";
import {
  GroupingScreen,
  MasterDataScreen,
  ValidationCentreScreen,
  VoucherExplorerScreen,
} from "./screens/ReviewScreens";
import {
  BatchManagerScreen,
  ConnectionManagerScreen,
  PostingMonitorScreen,
  ReconciliationScreen,
  SettingsBackupScreen,
} from "./screens/DeliverScreens";
import { useWorkbench } from "./store/workbench";
import type { ProgressEventDto } from "./types/ipc";

export const App: React.FC = () => {
  const { activeScreen, loadWorkspaces } = useWorkbench();
  const [searchQuery, setSearchQuery] = useState("");

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void loadWorkspaces();
    let unlisten: (() => void) | undefined;
    void listen<ProgressEventDto>("opentally://progress", (event) => {
      useWorkbench.getState().setProgress(event.payload);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, [loadWorkspaces]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);

      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "z") {
        if (inInput) return;
        const st = useWorkbench.getState();
        if (st.busy) return;
        if (e.shiftKey && st.canRedo) {
          e.preventDefault();
          void st.redoVouchers();
        } else if (!e.shiftKey && st.canUndo) {
          e.preventDefault();
          void st.undoVouchers();
        }
        return;
      }

      if (inInput) return;

      if (e.key === "/") {
        e.preventDefault();
        const el = document.getElementById("global-search-input") as HTMLInputElement | null;
        el?.focus();
        return;
      }

      if (e.key === "j" || e.key === "k") {
        const st = useWorkbench.getState();
        if (st.activeScreen !== "vouchers" || st.vouchers.length === 0) return;
        const idx = st.vouchers.findIndex((v) => v.id === st.selectedVoucherId);
        const nextIdx =
          e.key === "j"
            ? Math.min(st.vouchers.length - 1, idx < 0 ? 0 : idx + 1)
            : Math.max(0, idx <= 0 ? 0 : idx - 1);
        useWorkbench.setState({ selectedVoucherId: st.vouchers[nextIdx].id });
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const renderScreen = () => {
    switch (activeScreen) {
      case "dashboard":
        return <DashboardScreen />;
      case "import-studio":
        return <ImportStudioScreen />;
      case "mapping":
        return <MappingScreen />;
      case "source-preview":
        return <SourcePreviewScreen searchQuery={searchQuery} />;
      case "grouping":
        return <GroupingScreen />;
      case "vouchers":
        return <VoucherExplorerScreen searchQuery={searchQuery} />;
      case "validation":
        return <ValidationCentreScreen searchQuery={searchQuery} />;
      case "masters":
        return <MasterDataScreen searchQuery={searchQuery} />;
      case "batches":
        return <BatchManagerScreen />;
      case "posting":
        return <PostingMonitorScreen />;
      case "reconciliation":
        return <ReconciliationScreen />;
      case "connections":
        return <ConnectionManagerScreen />;
      case "settings":
        return <SettingsBackupScreen />;
    }
  };

  return (
    <AppShell searchQuery={searchQuery} onSearchChange={setSearchQuery}>
      {renderScreen()}
    </AppShell>
  );
};

export default App;
