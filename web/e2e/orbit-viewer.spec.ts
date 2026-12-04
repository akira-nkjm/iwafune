import { expect, type Page } from "@playwright/test";
import { test } from "./fixtures";

test.use({ viewport: { width: 1400, height: 900 }, locale: "en-US" });

// 軌道ビューアは、デモの全フェーズの軌道を作ってから描く（デバッグビルドの CLI では時間がかかる）。
const loaded = { timeout: 90_000 };

const horizontalOverflow = (page: Page) =>
  page.evaluate(() => {
    const root = document.documentElement;
    return Math.max(root.scrollWidth, document.body.scrollWidth) - root.clientWidth;
  });

test("the orbit viewer lists the phases, switches to the ground track and moves the time", async ({
  page,
  gui,
}) => {
  await gui.open(gui.sidebar.locator('a[href="/conditions/orbit"]'));
  await gui.main.getByRole("link", { name: "Viewer", exact: true }).click();
  await expect.poll(() => new URL(page.url()).pathname).toBe("/conditions/orbit/viewer");

  // フェーズの一覧: 描くスイッチと、時刻を動かすフェーズを選ぶボタンがフェーズごとにある。
  const phases = gui.main.getByRole("list", { name: "Phases" });
  await expect(phases).toBeVisible(loaded);
  const toggles = phases.getByRole("switch");
  await expect(toggles.first()).toBeVisible(loaded);
  expect(await toggles.count()).toBeGreaterThan(0);
  expect(await phases.getByRole("button", { name: /^Move the time of / }).count()).toBe(
    await toggles.count(),
  );

  // 3D が初めの表示: 場面（canvas）と視点の操作。
  await expect(gui.main.getByTestId("orbit-3d").locator("canvas")).toBeVisible(loaded);
  await expect(gui.main.getByTestId("view-cube-controls").getByRole("button")).toHaveCount(2);

  // 地上軌跡に切り替える: 地図と直下点、海岸線を描かない旨の注記。
  await gui.main.getByRole("radio", { name: "Ground track" }).click();
  const map = gui.main.getByTestId("ground-track-map");
  await expect(map).toBeVisible();
  await expect(gui.main.getByText("Coastlines are not drawn", { exact: false })).toBeVisible();
  const point = gui.main.getByTestId("sub-satellite-point");
  await expect(point).toBeVisible();

  // 時刻のスライダーを端まで動かすと、読み出しの経過と直下点の位置が変わる。
  const slider = gui.main.getByRole("slider", { name: "Time from the start of the phase" });
  const readout = gui.main.getByTestId("viewer-readout");
  await expect(readout).toBeVisible();
  const elapsedBefore = (await readout.textContent()) ?? "";
  const xBefore = await point.getAttribute("cx");
  await slider.focus();
  await slider.press("End");
  await expect(readout).not.toHaveText(elapsedBefore);
  await expect(point).not.toHaveAttribute("cx", xBefore ?? "");
  await slider.press("Home");
  await expect(readout).toHaveText(elapsedBefore);

  // 描くフェーズをすべて外すと案内が出て、1 つ戻すと地図に戻る。
  for (const toggle of await toggles.all()) {
    if ((await toggle.getAttribute("aria-checked")) === "true") await toggle.click();
  }
  await expect(
    gui.main.getByText("Choose a phase to draw.", { exact: true }).first(),
  ).toBeVisible();
  await toggles.first().click();
  await expect(map).toBeVisible();

  // 3D に戻せる。
  await gui.main.getByRole("radio", { name: "3D", exact: true }).click();
  await expect(gui.main.getByTestId("orbit-3d").locator("canvas")).toBeVisible();
});

for (const width of [1400, 900]) {
  test(`the orbit viewer fits the document width at ${width} px`, async ({ page, gui }) => {
    await page.setViewportSize({ width, height: 900 });
    await gui.open(gui.sidebar.locator('a[href="/conditions/orbit"]'));
    await gui.main.getByRole("link", { name: "Viewer", exact: true }).click();
    await expect.poll(() => new URL(page.url()).pathname).toBe("/conditions/orbit/viewer");
    await expect(gui.main.getByRole("list", { name: "Phases" })).toBeVisible(loaded);
    await expect(gui.main.getByTestId("orbit-3d").locator("canvas")).toBeVisible(loaded);
    await page.evaluate(() => document.fonts.ready);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await gui.main.getByRole("radio", { name: "Ground track" }).click();
    await expect(gui.main.getByTestId("ground-track-map")).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
}
