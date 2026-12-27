import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { expect, type Locator, type Page, test } from "@playwright/test";
import { drag, type Point, pointIn, settled } from "./mouse";
import { withProject } from "./project";

test.use({ viewport: { width: 1600, height: 1000 }, locale: "en-US" });

const node = (page: Page, id: string) => page.locator(`.react-flow__node[data-id="${id}"]`);

/** 図の座標での位置と大きさ（表示の拡大率と移動によらない） */
const placeOf = (target: Locator) =>
  target.evaluate((el) => {
    const m = new DOMMatrix((el as HTMLElement).style.transform);
    const { offsetWidth: w, offsetHeight: h } = el as HTMLElement;
    return { x: m.e, y: m.f, w, h };
  });

/** 図の表示の移動と拡大率 */
const viewOf = (page: Page) =>
  page.locator(".react-flow__viewport").evaluate((el) => {
    const m = new DOMMatrix(getComputedStyle(el).transform);
    return { x: Math.round(m.e), y: Math.round(m.f), zoom: m.a };
  });

async function openDiagram(page: Page, url: string) {
  await page.goto(url);
  await page.locator('#app-sidebar a[href="/design/diagram"]').click();
  await expect(page.locator(".react-flow__node-card").first()).toBeVisible({ timeout: 90_000 });
  return settled(() => viewOf(page));
}

test("system diagram: cards and frames are moved and resized with the mouse, and the result is saved", async ({
  page,
}) => {
  // 図の位置を保存するので、ほかのテストと共有しないプロジェクトを使う
  await withProject(async ({ dir, url }) => {
    const { zoom } = await openDiagram(page, url);
    const saved = () => readFile(join(dir, "view", "electrical.toml"), "utf8").catch(() => "");
    // 保存すると設計を読み直してノードを置き直し、選択が外れる。次の操作と重ならないよう、描き直しまで待つ
    const redrawn = () => settled(() => page.locator(".react-flow__nodes").innerHTML());
    const dragAndReload = async (target: Locator, by: Point) => {
      const reload = page.waitForResponse(
        (r) => r.request().method() === "GET" && new URL(r.url()).pathname === "/api/v1/design",
      );
      await drag(page, await pointIn(target), { x: by.x * zoom, y: by.y * zoom });
      await (await reload).finished();
      await redrawn();
    };
    // 取り消し・やり直しの途中に押したキーは無視されるので、終わりの知らせが出るまで待つ
    const step = async (keys: string, done: RegExp) => {
      await page.keyboard.press(keys);
      await expect(page.getByText(done).first()).toBeVisible();
      await redrawn();
    };
    const card = node(page, "card:OBC");
    const frame = node(page, "group:cdh");

    // カード: 名前を持って動かす（端子を持つと線を引いてしまう）。動かすときと
    // 保存するときに 10 px 刻みへ揃えるので、動いた量は合わせて 15 px までずれる。
    // あとで引く枠の右下の角に重ならないよう、左上へ動かす
    const name = card.getByTitle("OBC", { exact: true });
    const start = await placeOf(card);
    const untouched = await saved();
    await dragAndReload(name, { x: -60, y: -40 });
    await expect.poll(saved).toMatch(/^OBC\s+=/m);
    const moved = await settled(() => placeOf(card));
    expect(Math.abs(moved.x - start.x + 60)).toBeLessThanOrEqual(15);
    expect(Math.abs(moved.y - start.y + 40)).toBeLessThanOrEqual(15);

    // 元に戻すとカードは元の場所へ、やり直すと動かした場所へ戻る
    const cardSaved = await saved();
    await step("Control+z", /^Undo: /);
    await expect.poll(saved).toBe(untouched);
    await expect.poll(() => placeOf(card)).toEqual(start);
    await step("Control+Shift+z", /^Redo: /);
    await expect.poll(saved).toBe(cardSaved);
    await expect.poll(() => placeOf(card)).toEqual(moved);

    // 枠: 名前を持って動かすと、中のカードも一緒に動く
    const label = frame.locator("div.font-bold");
    const frameStart = await placeOf(frame);
    await dragAndReload(label, { x: -50, y: 30 });
    await expect.poll(saved).toMatch(/^cdh\s+=/m);
    const frameMoved = await settled(() => placeOf(frame));
    expect(frameMoved.x).toBeLessThan(frameStart.x);
    expect(frameMoved.y).toBeGreaterThan(frameStart.y);
    const carried = await placeOf(card);
    expect(carried.x - moved.x).toBe(frameMoved.x - frameStart.x);
    expect(carried.y - moved.y).toBe(frameMoved.y - frameStart.y);

    // 枠の大きさ: 選ぶと出る右下の角を引く
    await label.click();
    const corner = frame.locator(".react-flow__resize-control.handle.bottom.right");
    await expect(corner).toBeVisible();
    const before = await saved();
    await dragAndReload(corner, { x: 80, y: 60 });
    await expect.poll(saved).not.toBe(before);
    const resized = await settled(() => placeOf(frame));
    expect(resized.w).toBeGreaterThan(frameMoved.w + 60);
    expect(resized.h).toBeGreaterThan(frameMoved.h + 40);
    expect([resized.x, resized.y]).toEqual([frameMoved.x, frameMoved.y]);

    // 読み直しても、動かした場所と大きさのまま（保存は 10 px 刻み）
    await openDiagram(page, url);
    for (const [target, last] of [
      [card, carried],
      [frame, resized],
    ] as const) {
      const now = await placeOf(target);
      for (const key of ["x", "y", "w", "h"] as const)
        expect(Math.abs(now[key] - last[key]), key).toBeLessThanOrEqual(10);
    }

    // 元に戻すと、枠が引く前の大きさに戻る
    await page.keyboard.press("Control+z");
    await expect.poll(saved).toBe(before);
    await expect.poll(async () => (await placeOf(frame)).w).toBe(frameMoved.w);
  });
});

test("system diagram: a frame stays selected while the rest of the app reloads after a move", async ({
  page,
}) => {
  await withProject(async ({ dir, url }) => {
    const { zoom } = await openDiagram(page, url);
    const saved = () => readFile(join(dir, "view", "electrical.toml"), "utf8").catch(() => "");
    const frame = node(page, "group:cdh");
    const label = frame.locator("div.font-bold");
    const corner = frame.locator(".react-flow__resize-control.handle.bottom.right");

    // 移動を保存すると、設計のほかに診断やバジェットなども読み直す。設計だけを先に返し、ほかは止めておく
    let release = () => {};
    const released = new Promise<void>((resolve) => {
      release = resolve;
    });
    let held = 0;
    await page.route(
      (at) => at.pathname.startsWith("/api/v1/") && at.pathname !== "/api/v1/design",
      async (route) => {
        if (route.request().method() === "GET") {
          held += 1;
          await released;
        }
        await route.continue();
      },
    );
    const reload = page.waitForResponse(
      (r) => r.request().method() === "GET" && new URL(r.url()).pathname === "/api/v1/design",
    );
    await drag(page, await pointIn(label), { x: -50 * zoom, y: 30 * zoom });
    await (await reload).finished();
    await settled(() => page.locator(".react-flow__nodes").innerHTML());
    expect(held).toBeGreaterThan(0);

    // 新しい設計を描いたあとに選んだ枠は、残りの読み直しが済んでも（済むと知らせが出る）選ばれたまま
    await label.click();
    await expect(corner).toBeVisible();
    release();
    await expect(page.getByText(/^Move cdh/).first()).toBeVisible();
    await settled(() => page.locator(".react-flow__nodes").innerHTML());
    await expect(corner).toBeVisible();

    // 角を引くと、枠が動かずに大きくなる
    const before = await placeOf(frame);
    const file = await saved();
    await drag(page, await pointIn(corner), { x: 80 * zoom, y: 60 * zoom });
    await expect.poll(saved).not.toBe(file);
    const resized = await settled(() => placeOf(frame));
    expect(resized.w).toBeGreaterThan(before.w + 60);
    expect([resized.x, resized.y]).toEqual([before.x, before.y]);
  });
});

test("system diagram: dragging the empty canvas or the overview map moves the view", async ({
  page,
}) => {
  await withProject(async ({ url }) => {
    const start = await openDiagram(page, url);
    // 図の全体が入る表示では、キャンバスの左上の角の近くに何も無い
    const empty = await pointIn(page.locator(".react-flow__pane"), 0.01, 0.01);
    const pane = page.locator(".react-flow__pane");
    expect(await pane.evaluate((el, p) => document.elementFromPoint(p.x, p.y) === el, empty)).toBe(
      true,
    );
    for (const button of ["left", "middle"] as const) {
      const from = await viewOf(page);
      await drag(page, empty, { x: 120, y: 70 }, { button });
      await expect
        .poll(() => viewOf(page), button)
        .toEqual({ ...from, x: from.x + 120, y: from.y + 70 });
    }

    // 全体図の中のドラッグは、見えている範囲を動かす（図は逆へ動く）
    await page.getByRole("button", { name: "Show overview map" }).click();
    const map = page.locator(".react-flow__minimap");
    await expect(map).toBeVisible();
    const from = await viewOf(page);
    await drag(page, await pointIn(map), { x: 30, y: 20 });
    await expect.poll(async () => (await viewOf(page)).x).toBeLessThan(from.x - 30);
    expect((await viewOf(page)).y).toBeLessThan(from.y - 20);
    expect((await viewOf(page)).zoom).toBe(start.zoom);
  });
});
