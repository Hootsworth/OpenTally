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
});
