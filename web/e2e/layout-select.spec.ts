import { expect, type Page } from "@playwright/test";
import { test } from "./fixtures";

/** 3D の絵が続けて同じになる（視点の動きが終わる）まで待つ */
async function still(page: Page) {
  const canvas = page.getByRole("main").locator("canvas");
  let last = await canvas.screenshot();
  await expect
    .poll(
      async () => {
        const before = last;
        last = await canvas.screenshot();
        return last.equals(before);
      },
      { intervals: [250] },
    )
    .toBe(true);
}

test("3D layout: pressing a move handle keeps the selection, and pressing the part itself still reaches behind it", async ({
  page,
  gui,
}) => {
  await gui.open(gui.sidebar.getByTestId("nav-layout"));
  await gui.main
    .getByRole("complementary", { name: "Parts tree" })
    .getByText("STT", { exact: true })
    .click();
  const placement = gui.main.getByText(/^Placement of /);
  await expect(placement).toHaveText("Placement of STT");
  // ツリーで選ぶと視点が部品の中心へ寄り、つまみの中心が 3D の中ほどに来る
  await still(page);
  const box = await gui.main.locator("canvas").boundingBox();
  if (!box) throw new Error("Expected a visible canvas");
  const center = { x: box.x + box.width / 2, y: box.y + box.height / 2 };

  // どの点の奥にも別の部品があるので、つまみから外れていれば選択が移って失敗する
  for (const { name, dx, dy } of [
    { name: "center", dx: 0, dy: 0 },
    { name: "up arrow", dx: 0, dy: -15 },
    { name: "right arrow", dx: 14, dy: 5 },
    { name: "left arrow", dx: -13, dy: 7 },
  ]) {
    await test.step(name, async () => {
      await page.mouse.move(center.x + dx, center.y + dy);
      await page.mouse.down();
      await page.mouse.up();
      await still(page);
      await expect(placement).toHaveText("Placement of STT");
    });
  }

  // つまみの無い所では、選んでいる部品をもう一度押すと奥の部品を選ぶ
  await page.mouse.click(center.x - 60, center.y + 20);
  await expect(placement).toHaveText(/^Placement of (?!STT$)/);
});
