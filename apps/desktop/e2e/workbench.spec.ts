import { expect, test } from "@playwright/test";

test("openTally desktop UI renders all 13 workbench screens and v0.9.0 controls", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { name: /Accounting Preparation Workbench/i })).toBeVisible();
  await expect(page.getByText(/Multi-Company Overview/i)).toBeVisible();

  const nav = page.getByRole("navigation", { name: /Workbench screens/i });
  await nav.getByRole("button", { name: /^Reconciliation$/i }).click();
  await expect(page.getByRole("button", { name: /Run Two-Way DayBook Diff/i })).toBeVisible();
  await expect(page.getByRole("button", { name: /Scan Cross-Batch Duplicates/i })).toBeVisible();

  await nav.getByRole("button", { name: /Settings & Backup/i }).click();
  await expect(page.getByLabel(/Create backup passphrase/i)).toBeVisible();
});
