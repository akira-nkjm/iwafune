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
