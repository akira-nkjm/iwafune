import { expect } from "@playwright/test";
import { test } from "./fixtures";

test("the 3D layout paints visible geometry and exposes the cube controls", async ({
  page,
  gui,
}) => {
  // WebGL の描画結果を次のフレームまで読めるようにしてから 3D ページを開く。
  await page.evaluate(() => {
    const prototype = HTMLCanvasElement.prototype;
    prototype.getContext = new Proxy(prototype.getContext, {
      apply(getContext, canvas, args) {
        const [kind, options] = args;
        return Reflect.apply(
          getContext,
          canvas,
          kind === "webgl2" ? [kind, { ...options, preserveDrawingBuffer: true }] : args,
        );
      },
    });
  });
  await gui.open(gui.sidebar.getByTestId("nav-layout"));
  const canvas = gui.main.locator("canvas");
  await expect(canvas).toBeVisible();
  await expect
    .poll(() =>
      canvas.evaluate((scene) => {
        const sample = document.createElement("canvas");
        sample.width = 96;
        sample.height = 96;
        const ctx = sample.getContext("2d");
        if (!ctx) return false;
        ctx.drawImage(scene as HTMLCanvasElement, 0, 0, sample.width, sample.height);
        const { data } = ctx.getImageData(0, 0, sample.width, sample.height);
        // 一様な背景しか描かれていない場合も失敗にする。
        return data.some((channel, index) => channel !== data[index % 4]);
      }),
    )
    .toBe(true);

  const controls = gui.main.getByTestId("view-cube-controls").getByRole("button");
  await expect(controls).toHaveCount(2);
  for (const control of await controls.all()) {
    await expect(control).toBeVisible();
    await expect(control).toBeEnabled();
  }
});
