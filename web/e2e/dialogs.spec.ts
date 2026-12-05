import { expect, type Locator } from "@playwright/test";
import { expectInViewport, test } from "./fixtures";

const dialogs = [
  {
    name: "add component",
    nav: "nav-components",
    opener: "add-component",
    async fill(dialog: Locator) {
      await dialog.locator("#add-part-id").fill("E2E_COMPONENT");
      await dialog.locator("[cmdk-input]").fill("local/rw_10mNms");
      await dialog.getByRole("listbox").getByRole("option").click();
    },
  },
  {
    name: "add analysis case",
    nav: "nav-cases",
    opener: "add-case",
    async fill(dialog: Locator) {
      await dialog.locator("#case-id").fill("e2e_case");
    },
  },
  {
    name: "add shared catalog",
    nav: "nav-catalog",
    opener: "shared-catalogs",
    nested: true,
    async fill(dialog: Locator) {
      await dialog.locator("#shared-name").fill("e2e-catalog");
      await dialog.locator("#shared-git").fill("https://example.test/catalog.git");
    },
  },
];

for (const { width, height, locale } of [
  { width: 1440, height: 900, locale: "en-US" },
  { width: 1024, height: 700, locale: "ja-JP" },
]) {
  test.describe(`${width}×${height} (${locale})`, () => {
    test.use({ viewport: { width, height }, locale });

    for (const { name, nav, opener, nested, fill } of dialogs) {
      test(name, async ({ page, gui }) => {
        await expect(page.locator("html")).toHaveAttribute("lang", locale.slice(0, 2));
        await gui.open(gui.sidebar.getByTestId(nav));
        const pageOpener = gui.main.getByTestId(opener);
        await pageOpener.click();
        const add = page.getByRole("dialog").locator('[data-opener="add"]');
        if (nested) await add.click();

        const dialog = page.getByRole("dialog").filter({ has: page.locator("form") });
        await fill(dialog);
        const confirm = dialog.locator('button[type="submit"]');
        await expect(confirm).toBeEnabled();
        await expectInViewport(dialog, page);
        // 長いダイアログは枠の中でスクロールする設計なので、確定ボタンはスクロールで届けばよい。
        await confirm.scrollIntoViewIfNeeded();
        await expectInViewport(confirm, page);
        // 実際のクリックと同じ検査をし、確定せずにキャンセルで閉じる。
        await confirm.click({ trial: true });
        await dialog.locator('[data-slot="dialog-footer"] button[type="button"]').click();
        await expect(dialog).toHaveCount(0);

        await expect(nested ? add : pageOpener).toBeFocused();
      });
    }
  });
}
