import { expect, type Locator, type Page, test } from "@playwright/test";
import { withProject } from "./project";

test.use({ viewport: { width: 1400, height: 900 }, locale: "en-US" });

/** 要素の真ん中をつかんで動かす。`locator.hover` と違い、上に別の要素が重なっていれば、その要素をつかむ */
async function drag(page: Page, handle: Locator, dx: number, dy: number) {
  const box = await handle.boundingBox();
  if (!box) throw new Error("the handle is not drawn");
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y + dy, { steps: 5 });
  await page.mouse.up();
}

test("system diagram: a selected line can be rerouted with its handles", async ({ page }) => {
  // 線の経路を保存するので、ほかのテストと共有しないプロジェクトを使う
  await withProject(async ({ url }) => {
    await page.goto(url);
    await page.locator('#app-sidebar a[href="/design/diagram"]').click();
    const edge = page.locator('.react-flow__edge[data-id="CAN_BUS#1"]');
    const path = edge.locator("path.react-flow__edge-path");
    await expect(path).toBeAttached({ timeout: 90_000 });
    const route = () => path.getAttribute("d");
    // 線の上の、この線がいちばん手前にある所を押して選ぶ
    const point = await edge.evaluate((el) => {
      const line = el.querySelector<SVGPathElement>("path.react-flow__edge-path");
      const m = line?.getScreenCTM();
      if (!line || !m) return null;
      for (let i = 1; i < 40; i++) {
        const p = line.getPointAtLength((line.getTotalLength() * i) / 40).matrixTransform(m);
        if (el.contains(document.elementFromPoint(p.x, p.y))) return { x: p.x, y: p.y };
      }
      return null;
    });
    if (!point) throw new Error("the line is covered everywhere");
    await page.mouse.click(point.x, point.y);

    // 区間・曲がり角・端の取っ手のどれも、動かすと経路が変わり、保存した経路が読み直しても残る
    let corners: [number, number][] = [];
    for (const [title, dx, dy] of [
      ["Drag segment (double click to add bends)", 40, 40],
      ["Drag bend (double click to remove)", 30, 30],
      ["Drag the end to any point on the card edge", 0, 12],
    ] as const) {
      const before = await route();
      const saved = page.waitForResponse(
        (r) =>
          r.request().method() === "POST" &&
          (r.request().postData() ?? "").includes("set_view_edge"),
      );
      // 次の編集は、保存のあとに読み直した設計の上で行う（読み直す前だと revision の衝突で弾かれる）
      const reread = saved.then(() =>
        page.waitForResponse((r) => new URL(r.url()).pathname === "/api/v1/design"),
      );
      await drag(page, page.getByTitle(title, { exact: true }).nth(1), dx, dy);
      const response = await saved;
      expect(response.ok(), title).toBe(true);
      corners = response.request().postDataJSON().ops[0].edge.points.slice(1, -1);
      await reread;
      await expect.poll(route, title).not.toBe(before);
    }
    expect(corners.length).toBeGreaterThan(0);
    await page.reload();
    await expect(path).toBeAttached({ timeout: 90_000 });
    // 端のつなぎ直し（followEnds）で端子の描画のずれぶん動くことがあるので、4 px までの差は同じとみなす
    const drawn = [...((await route()) ?? "").matchAll(/L (\S+) (\S+)/g)].map((m) => [
      Number(m[1]),
      Number(m[2]),
    ]);
    for (const [x, y] of corners)
      expect(
        drawn.some(([u = 0, v = 0]) => Math.abs(u - x) <= 4 && Math.abs(v - y) <= 4),
        `${x},${y} in ${JSON.stringify(drawn)}`,
      ).toBe(true);
  });
});
