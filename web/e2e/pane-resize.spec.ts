import { expect } from "@playwright/test";
import { test } from "./fixtures";
import { drag, pointIn } from "./mouse";

test.use({ viewport: { width: 1600, height: 900 }, locale: "en-US" });

test("the border between a list and its detail is dragged, and the width is kept", async ({
  page,
  gui,
}) => {
  await gui.open(gui.sidebar.getByTestId("nav-components"));
  const separator = gui.main.getByRole("separator", { name: "Resize tree column" });
  const width = async () => Number(await separator.getAttribute("aria-valuenow"));
  const list = separator.locator("xpath=preceding-sibling::div[1]");
  const detail = separator.locator("xpath=following-sibling::aside[1]");

  // ツリー: 右へ引くと一覧が広がり、範囲の端（320〜380 px）で止まる
  await gui.main.locator('a[href$="?view=tree"]').click();
  await expect(separator).toHaveAttribute("aria-valuenow", "350");
  await drag(page, await pointIn(separator), { x: 20, y: 0 });
  await expect.poll(width).toBe(370);
  expect((await list.boundingBox())?.width).toBe(370);
  await drag(page, await pointIn(separator), { x: 200, y: 0 });
  await expect.poll(width).toBe(380);
  await drag(page, await pointIn(separator), { x: -300, y: 0 });
  await expect.poll(width).toBe(320);

  // 一覧: 左へ引くと詳細が広がる
  await gui.main.locator('a[href$="?view=overview"]').click();
  await gui.main.getByText("OBC", { exact: true }).first().click();
  await expect(separator).toHaveAttribute("aria-valuenow", "560");
  await drag(page, await pointIn(separator), { x: -100, y: 0 });
  await expect.poll(width).toBe(660);
  expect((await detail.boundingBox())?.width).toBe(660);

  // 読み直しても、それぞれの幅を覚えている
  await gui.settled();
  await page.reload();
  await expect(separator).toHaveAttribute("aria-valuenow", "660");
  await gui.settled();
  await gui.main.locator('a[href$="?view=tree"]').click();
  await expect(separator).toHaveAttribute("aria-valuenow", "320");
});
