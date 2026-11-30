import { expect } from "@playwright/test";
import { test } from "./fixtures";

test.use({ viewport: { width: 1400, height: 900 } });
test.setTimeout(420_000); // 全ページを順に開く

for (const locale of ["en-US", "ja-JP"]) {
  test.describe(locale, () => {
    test.use({ locale });

    test("every sidebar page loads and fits the document width", async ({ page, gui }) => {
      await expect(page.locator("html")).toHaveAttribute("lang", locale.slice(0, 2));
      // 系のリンクは設計の定義を受け取ってから表示される。
      await expect(gui.sidebar.locator("#app-sidebar-systems a").first()).toBeVisible();
      const paths = await gui.sidebar
        .getByRole("link")
        .evaluateAll((links) => links.map((link) => (link as HTMLAnchorElement).pathname));
      for (const path of paths) {
        await test.step(path, async () => {
          await gui.open(gui.sidebar.locator(`a[href="${path}"]`));
          await page.evaluate(async () => {
            await document.fonts.ready;
          });
          const overflow = await page.evaluate(() => {
            const root = document.documentElement;
            return Math.max(root.scrollWidth, document.body.scrollWidth) - root.clientWidth;
          });
          expect(overflow).toBeLessThanOrEqual(0);
        });
      }
    });
  });
}
