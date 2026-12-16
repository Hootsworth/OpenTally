import React, { useEffect, useState } from "react";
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

export const App: React.FC = () => {
  const { activeScreen, loadWorkspaces } = useWorkbench();
  const [searchQuery, setSearchQuery] = useState("");

  useEffect(() => {
    if (isTauriRuntime()) {
      void loadWorkspaces();
    }
  }, [loadWorkspaces]);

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
