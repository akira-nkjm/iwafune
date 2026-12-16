import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { test } from "./fixtures";

test.use({ viewport: { width: 1440, height: 900 }, locale: "en-US" });

test("catalog picker: arrow keys move and Enter picks without submitting the dialog", async ({
  page,
  gui,
}) => {
  await gui.open(gui.sidebar.getByTestId("nav-components"));
  await gui.main.getByTestId("add-component").click();
  const dialog = page.getByRole("dialog").filter({ has: page.locator("form") });
  await dialog.locator("#add-part-id").fill("E2E_PICK");
  const input = dialog.locator("[cmdk-input]");
  await input.fill("local/");
  const options = dialog.getByRole("listbox").getByRole("option");
  await expect.poll(() => options.count()).toBeGreaterThan(1);
  await expect(options.first()).toHaveAttribute("aria-selected", "true");
  const second = await options.nth(1).locator("span.font-mono").first().textContent();
  await input.press("ArrowDown");
  await expect(options.nth(1)).toHaveAttribute("aria-selected", "true");
  await input.press("Enter");
  // 選ばれて欄が「選んだ品」の表示に変わり、ダイアログは開いたまま（送信されていない）
  await expect(dialog.getByTestId("catalog-chosen")).toContainText(second ?? "");
  await expect(dialog).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(1);
  await expect(dialog.locator("#add-part-id")).toHaveValue("E2E_PICK");
});

test("maneuver dialog: clearing the departure date drops the hidden swing-by and saves", async ({
  page,
  gui,
  project,
}) => {
  await gui.open(gui.sidebar.locator('a[href="/systems/propulsion"]'));
  await page.getByRole("link", { name: "Maneuvers", exact: true }).click();
  await page.getByRole("button", { name: "Add maneuver" }).first().click();
  const dialog = page.getByRole("dialog").filter({ has: page.locator("form") });
  await dialog.locator("#mv-id").fill("E2E_MARS");
  await dialog.locator("#mv-body").selectOption("mars");
  await dialog.locator("#mv-depart").fill("2028-12-10T00:00:00Z");
  await dialog.locator("#mv-arrive").fill("2029-09-25T00:00:00Z");
  await dialog.getByRole("button", { name: "Add swing-by" }).click();
  await dialog.getByPlaceholder("venus@2029-02-01T00:00:00Z").fill("venus@2029-02-01T00:00:00Z");
  await dialog.locator("#mv-depart").fill("");
  await dialog.locator("#mv-arrive").fill("");
  await dialog.locator("#mv-altitude").fill("600 km");
  // 隠れた欄が消え、確定できる
  await expect(dialog.getByPlaceholder("venus@2029-02-01T00:00:00Z")).toHaveCount(0);
  const confirm = dialog.locator('button[type="submit"]');
  await expect(confirm).toBeEnabled();
  await confirm.click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(
    page.getByRole("main").getByRole("cell", { name: "E2E_MARS" }).first(),
  ).toBeVisible();
  const saved = await readFile(join(project.dir, "maneuvers", "E2E_MARS.toml"), "utf8");
  expect(saved).toContain("mars");
  expect(saved).not.toContain("venus");
});
