import { expect, type Locator, type Page } from "@playwright/test";

export type Point = { x: number; y: number };

/** 要素の中の点（既定は中ほど。`fx`・`fy` は左上からの割合） */
export async function pointIn(target: Locator, fx = 0.5, fy = 0.5): Promise<Point> {
  const box = await target.boundingBox();
  if (!box) throw new Error("Expected a visible element");
  return { x: box.x + box.width * fx, y: box.y + box.height * fy };
}

/**
 * 実際のマウスで押して、動かして、離す。要素ではなく画面の点を押すので、対象がほかの要素に隠れていれば動かず、
 * 結果の確認で失敗する。
 */
export async function drag(
  page: Page,
  from: Point,
  by: Point,
  { button = "left" }: { button?: "left" | "middle" | "right" } = {},
) {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down({ button });
  await page.mouse.move(from.x + by.x, from.y + by.y, { steps: 10 });
  await page.mouse.up({ button });
}

/** 値が続けて同じになる（動きが終わる）まで待ち、その値を返す */
export async function settled<T>(read: () => Promise<T>): Promise<T> {
  let last = await read();
  // `poll` の最初の比較は間を置かないので、動き出す前の値どうしを比べないよう先に待つ
  await new Promise((resolve) => setTimeout(resolve, 250));
  await expect
    .poll(
      async () => {
        const before = JSON.stringify(last);
        last = await read();
        return JSON.stringify(last) === before;
      },
      { intervals: [250] },
    )
    .toBe(true);
  return last;
}
