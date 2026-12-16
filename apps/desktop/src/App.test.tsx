import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import App from "./App";

describe("openTally Desktop Shell", () => {
  it("renders all 13 workflow screens without dead tabs", () => {
    render(<App />);
    expect(screen.getByText(/Accounting Preparation/i)).toBeTruthy();

    const nav = screen.getByRole("navigation", { name: /Workbench screens/i });
    const labels = [
      "Import Studio",
      "Column Mapping",
      "Source Preview",
      "Grouping",
      "Vouchers",
      "Validation",
      "Masters",
      "Batches",
      "Posting Monitor",
      "Reconciliation",
      "Connections",
      "Settings & Backup",
      "Dashboard",
    ];

    for (const label of labels) {
      const btn = within(nav).getByRole("button", { name: new RegExp(label, "i") });
      fireEvent.click(btn);
      expect(btn.getAttribute("aria-current")).toBe("page");
    }
  });

  it("renders v0.3.0 operator toolbar, bulk warning acknowledgement, GST mapping fields, and keyboard shortcuts", () => {
    render(<App />);
    const nav = screen.getByRole("navigation", { name: /Workbench screens/i });

    // Voucher Explorer bulk & undo/redo toolbar + Bank Narration Rules panel
    fireEvent.click(within(nav).getByRole("button", { name: /^Vouchers$/i }));
    expect(screen.getByRole("button", { name: /Auto Round-Off/i })).toBeTruthy();
    expect(screen.getByRole("button", { name: /Undo voucher edit/i })).toBeTruthy();
    expect(screen.getByRole("button", { name: /Redo voucher edit/i })).toBeTruthy();
    const bankRulesBtn = screen.getByRole("button", { name: /Bank Narration Rules/i });
    fireEvent.click(bankRulesBtn);
    expect(screen.getByRole("button", { name: /Apply Narration Rules/i })).toBeTruthy();

    // Validation Centre bulk warning acknowledgement
    fireEvent.click(within(nav).getByRole("button", { name: /^Validation$/i }));
    expect(screen.getByRole("button", { name: /Acknowledge All Open Warnings/i })).toBeTruthy();

    // Column Mapping includes Credit Note / Debit Note, Preset Picker & Portable Template actions
    fireEvent.click(within(nav).getByRole("button", { name: /Column Mapping/i }));
    expect(screen.getByRole("option", { name: "Credit Note" })).toBeTruthy();
    expect(screen.getByRole("option", { name: "Debit Note" })).toBeTruthy();
    expect(screen.getByLabelText(/Bank or platform preset/i)).toBeTruthy();
    expect(screen.getByRole("button", { name: /Import \.opentally-template\.json/i })).toBeTruthy();

    // "/" keyboard shortcut focuses header search input
    fireEvent.keyDown(window, { key: "/" });
    expect(document.activeElement?.id).toBe("global-search-input");
  });

  it("renders v0.9.0 multi-company overview, two-way DayBook diff, duplicate forensics, and encrypted backups", () => {
    render(<App />);
    const nav = screen.getByRole("navigation", { name: /Workbench screens/i });

    // Dashboard Multi-Company Overview
    fireEvent.click(within(nav).getByRole("button", { name: /^Dashboard$/i }));
    expect(screen.getByText(/Multi-Company Overview/i)).toBeTruthy();

    // Reconciliation Two-Way Diff & Cross-Batch Duplicate Forensics
    fireEvent.click(within(nav).getByRole("button", { name: /^Reconciliation$/i }));
    expect(screen.getByText(/Two-Way Tally DayBook Diff & Cross-Batch Duplicate Forensics/i)).toBeTruthy();
    expect(screen.getByLabelText(/Tally DayBook XML path/i)).toBeTruthy();
    expect(screen.getByRole("button", { name: /Run Two-Way DayBook Diff/i })).toBeTruthy();
    expect(screen.getByRole("button", { name: /Scan Cross-Batch Duplicates/i })).toBeTruthy();

    // Settings AES-256-GCM Encrypted Backup fields
    fireEvent.click(within(nav).getByRole("button", { name: /Settings & Backup/i }));
    expect(screen.getByLabelText(/Create backup passphrase/i)).toBeTruthy();
    expect(screen.getByLabelText(/Verify backup passphrase/i)).toBeTruthy();
  });
});
