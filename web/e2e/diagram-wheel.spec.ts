import { expect } from "@playwright/test";
import { test } from "./fixtures";

test("the wheel pans the system diagram and Ctrl / Cmd + wheel zooms it", async ({ page, gui }) => {
  await gui.open(gui.sidebar.getByTestId("nav-diagram"));
  const canvas = gui.main.locator(".react-flow");
  await expect(canvas.locator(".react-flow__node").first()).toBeVisible();
  const view = () =>
    canvas.locator(".react-flow__viewport").evaluate((v) => {
      const m = new DOMMatrix(getComputedStyle(v).transform);
      return { x: Math.round(m.e), y: Math.round(m.f), zoom: m.a };
    });
  const box = await canvas.boundingBox();
  if (!box) throw new Error("Expected the diagram to have a size");
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  // 最初の全体表示が終わるまで待つ
  let start = await view();
  await expect
    .poll(async () => {
      const before = start;
      start = await view();
      return JSON.stringify(before) === JSON.stringify(start);
    })
    .toBe(true);

  await page.mouse.wheel(0, 100);
  await expect.poll(view).toEqual({ ...start, y: start.y - 50 });
  await page.mouse.wheel(0, -100);
  await expect.poll(view).toEqual(start);

  // Shift + ホイールは、ブラウザによって縦の量でも横の量でも届く
  await page.keyboard.down("Shift");
  await page.mouse.wheel(0, 100);
  await expect.poll(view).toEqual({ ...start, x: start.x - 50 });
  await page.mouse.wheel(-100, 0);
  await expect.poll(view).toEqual(start);
  await page.keyboard.up("Shift");

  for (const key of ["Control", "Meta"]) {
    await page.keyboard.down(key);
    await page.mouse.wheel(0, -100);
    await expect.poll(async () => (await view()).zoom / start.zoom).toBeCloseTo(1.2, 2);
    await page.mouse.wheel(0, 100);
    await expect.poll(async () => (await view()).zoom).toBeCloseTo(start.zoom, 2);
    await page.keyboard.up(key);
  }
});
