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

    // Voucher Explorer bulk & undo/redo toolbar
    fireEvent.click(within(nav).getByRole("button", { name: /^Vouchers$/i }));
    expect(screen.getByRole("button", { name: /Auto Round-Off/i })).toBeTruthy();
    expect(screen.getByRole("button", { name: /Undo voucher edit/i })).toBeTruthy();
    expect(screen.getByRole("button", { name: /Redo voucher edit/i })).toBeTruthy();

    // Validation Centre bulk warning acknowledgement
    fireEvent.click(within(nav).getByRole("button", { name: /^Validation$/i }));
    expect(screen.getByRole("button", { name: /Acknowledge All Open Warnings/i })).toBeTruthy();

    // Column Mapping includes Credit Note / Debit Note options
    fireEvent.click(within(nav).getByRole("button", { name: /Column Mapping/i }));
    expect(screen.getByRole("option", { name: "Credit Note" })).toBeTruthy();
    expect(screen.getByRole("option", { name: "Debit Note" })).toBeTruthy();

    // "/" keyboard shortcut focuses header search input
    fireEvent.keyDown(window, { key: "/" });
    expect(document.activeElement?.id).toBe("global-search-input");
  });
});
