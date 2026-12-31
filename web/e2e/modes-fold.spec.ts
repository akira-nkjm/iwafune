import { expect, test } from "@playwright/test";
import { withProject } from "./project";

test.use({ viewport: { width: 1600, height: 1000 }, locale: "en-US" });

test("mode table: a folded subsystem hides its parts, is skipped by the arrow keys and stays folded after a reload", async ({
  page,
}) => {
  await withProject(async ({ url }) => {
    await page.goto(url);
    await page.locator('#app-sidebar a[href="/design/modes"]').click();
    const table = page.getByRole("region", { name: "Component × mode" }).getByRole("table");
    const headings = table.locator('th[scope="rowgroup"] button');
    const parts = table.locator('tbody th[scope="row"]');
    await expect(headings.first()).toBeVisible({ timeout: 90_000 });
    const all = await parts.count();
    await expect(table.locator("tfoot")).toContainText(/\d W/, { timeout: 90_000 });
    const total = await table.locator("tfoot").textContent();

    // 2 番目のサブシステムをキーボードでたたむ
    const second = headings.nth(1);
    await second.focus();
    await page.keyboard.press("Enter");
    await expect(second).toHaveAttribute("aria-expanded", "false");
    await expect(second).toContainText(/\d+ parts?/);
    const hidden = Number((await second.textContent())?.match(/(\d+) parts?/)?.[1]);
    expect(hidden).toBeGreaterThan(0);
    await expect(parts).toHaveCount(all - hidden);
    await expect(table.locator("tfoot")).toHaveText(total ?? "");

    // 1 番目のサブシステムの最後の部品から下へ動くと、3 番目のサブシステムの最初の部品へ進む
    const cellOf = (row: number) =>
      table
        .locator("tbody tr")
        .filter({ has: page.locator('th[scope="row"]') })
        .nth(row)
        .locator("button[aria-keyshortcuts]")
        .first();
    // 1 番目のサブシステムの部品の数（次の見出しまでの行から、自分の見出しを除く）
    const before = await table.evaluate((el) => {
      const rows = [...el.querySelectorAll("tbody tr")];
      const at = rows.findIndex((r, i) => i > 0 && r.querySelector('th[scope="rowgroup"]'));
      return at - 1;
    });
    await cellOf(before - 1).focus();
    await page.keyboard.press("ArrowDown");
    await expect(cellOf(before)).toBeFocused();

    // 蝕への切り替えと、読み込み直しのあとも残る
    await page.getByRole("button", { name: "Eclipse", exact: true }).click();
    await expect(second).toHaveAttribute("aria-expanded", "false");
    await page.reload();
    await expect(second).toHaveAttribute("aria-expanded", "false", { timeout: 90_000 });
    await second.click();
    await expect(parts).toHaveCount(all);
  });
});
