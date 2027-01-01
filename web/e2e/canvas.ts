import { expect, type Page } from "@playwright/test";

/** 3D の絵が続けて同じになる（視点の動きが終わる）まで待ち、その絵を返す */
export async function still(page: Page) {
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
  return last;
}
