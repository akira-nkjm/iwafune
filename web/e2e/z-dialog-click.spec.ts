import { expect, type Locator, type Page } from "@playwright/test";
import { test } from "./fixtures";

// 確定すると設計に部品が増える。プロジェクトは spec どうしで共有なので、ほかの spec の後（ファイル名の順）に走らせる。

/** 欄に打った直後の検証結果（プレビュー）が出ても、押すボタンが動かないこと・1 回の押下で効くこと。 */
async function openAndFill(
  page: Page,
  gui: { open: (l: Locator) => Promise<void>; sidebar: Locator; main: Locator },
  id: string,
) {
  await gui.open(gui.sidebar.getByTestId("nav-components"));
  await gui.main.getByTestId("add-component").click();
  const dialog = page.getByRole("dialog").filter({ has: page.locator("form") });
  await dialog.locator("#add-part-id").fill(id);
  await dialog.locator("[cmdk-input]").fill("local/rw_10mNms");
  await dialog.getByRole("listbox").getByRole("option").click();
  return dialog;
}

const footerButtons = (dialog: Locator) => dialog.locator('[data-slot="dialog-footer"] button');

async function boxes(dialog: Locator) {
  return Promise.all([0, 1].map((i) => footerButtons(dialog).nth(i).boundingBox()));
}

test("打った直後でも、キャンセルは 1 回の押下で閉じる。検証が出ても押すボタンは動かない", async ({
  page,
  gui,
}) => {
  const dialog = await openAndFill(page, gui, "E2E_CLICK_CANCEL");
  // 検証結果（プレビュー）が出て落ち着くまで待つ。出たあとはボタンの位置が変わらない
  await expect(dialog.locator('button[type="submit"]')).toBeEnabled();
  const settled = await boxes(dialog);
  await page.waitForTimeout(1000);
  expect(await boxes(dialog)).toEqual(settled);
  await footerButtons(dialog).first().click();
  await expect(dialog).toHaveCount(0);
});

test("打った直後でも、確定は 1 回の押下で効く（最後に打った値が検査され、その値で確定する）", async ({
  page,
  gui,
}) => {
  const dialog = await openAndFill(page, gui, "E2E_CLICK_APPLY");
  const confirm = dialog.locator('button[type="submit"]');
  await expect(confirm).toBeEnabled();
  await confirm.click();
  await expect(dialog).toHaveCount(0);
  await expect(gui.main.getByText("E2E_CLICK_APPLY").first()).toBeVisible();
});

/** 検証の結果（プレビュー）が届いても、押すボタンの位置は変わらない（届く前・届いた後・落ち着いたあとで同じ） */
const stable = [
  {
    name: "add component",
    nav: "nav-components",
    opener: "add-component",
    async fill(dialog: Locator) {
      await dialog.locator("#add-part-id").fill("E2E_STABLE");
      await dialog.locator("[cmdk-input]").fill("local/rw_10mNms");
      await dialog.getByRole("listbox").getByRole("option").click();
    },
  },
  {
    name: "add analysis case",
    nav: "nav-cases",
    opener: "add-case",
    async fill(dialog: Locator) {
      await dialog.locator("#case-id").fill("e2e_stable_case");
    },
  },
];

for (const { width, height } of [
  { width: 1440, height: 900 },
  { width: 1024, height: 700 },
]) {
  test.describe(`${width}×${height}`, () => {
    test.use({ viewport: { width, height } });
    for (const { name, nav, opener, fill } of stable) {
      test(`${name}: the footer does not move when the validation result arrives`, async ({
        page,
        gui,
      }) => {
        await gui.open(gui.sidebar.getByTestId(nav));
        await gui.main.getByTestId(opener).click();
        const dialog = page.getByRole("dialog").filter({ has: page.locator("form") });
        await expect(footerButtons(dialog).first()).toBeVisible();
        const top = async () => (await footerButtons(dialog).first().boundingBox())?.y;
        // 最後の入力を終えた直後（検証の結果はまだ届いていない）の位置を基準にする。
        await fill(dialog);
        const opened = await top();
        // 結果が届いて落ち着くまで、位置が同じであること。
        const seen: (number | undefined)[] = [];
        const sampler = setInterval(() => {
          void top().then((y) => seen.push(y));
        }, 20);
        try {
          await expect(dialog.locator('button[type="submit"]')).toBeEnabled();
          await page.waitForTimeout(1000);
        } finally {
          clearInterval(sampler);
        }
        const settled = await top();
        expect(opened).toBeDefined();
        expect(settled).toBe(opened);
        expect(seen.filter((y) => y !== undefined && y !== opened)).toEqual([]);
      });
    }
  });
}
