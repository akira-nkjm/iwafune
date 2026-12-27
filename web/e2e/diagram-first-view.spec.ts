import { expect } from "@playwright/test";
import { test } from "./fixtures";

for (const viewport of [
  { width: 1600, height: 1000 },
  { width: 1280, height: 720 },
]) {
  test(`system diagram: opens with every card in view at ${viewport.width} px`, async ({
    page,
    gui,
  }) => {
    await page.setViewportSize(viewport);
    await gui.open(gui.sidebar.getByTestId("nav-diagram"));
    const canvas = gui.main.locator(".react-flow");
    const cards = canvas.locator(".react-flow__node-card");
    await expect(cards.first()).toBeVisible({ timeout: 90_000 });
    expect(await cards.count()).toBeGreaterThan(5);
    // 開いた直後のまま、拡大も移動もしない。全体を表示するので、どのカードも図の枠の中にある
    const outside = () =>
      canvas.evaluate((flow) => {
        const o = flow.getBoundingClientRect();
        return [...flow.querySelectorAll(".react-flow__node-card")].filter((el) => {
          const r = el.getBoundingClientRect();
          return r.left < o.left || r.right > o.right || r.top < o.top || r.bottom > o.bottom;
        }).length;
      });
    await expect.poll(outside).toBe(0);
  });
}
