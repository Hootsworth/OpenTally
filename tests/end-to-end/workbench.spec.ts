import { test, expect } from "@playwright/test";

test("openTally desktop web shell renders all 13 screens cleanly", async ({ page }) => {
  await page.goto("http://127.0.0.1:1420");
  await expect(page.getByText(/Accounting Preparation/i)).toBeVisible();

  const tabs = [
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

  for (const name of tabs) {
    const btn = page.getByRole("button", { name: new RegExp(name, "i") });
    await btn.click();
    await expect(btn).toHaveAttribute("aria-current", "page");
  }
});
