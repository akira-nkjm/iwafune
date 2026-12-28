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

/** 線の上の、この線がいちばん手前にある所を押して選ぶ */
async function select(page: Page, edge: Locator) {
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
}

test("system diagram: a selected line can be rerouted with its handles", async ({ page }) => {
  // 線の経路を保存するので、ほかのテストと共有しないプロジェクトを使う
  await withProject(async ({ url }) => {
    await page.goto(url);
    await page.locator('#app-sidebar a[href="/design/diagram"]').click();
    const edge = page.locator('.react-flow__edge[data-id="CAN_BUS#1"]');
    const path = edge.locator("path.react-flow__edge-path");
    await expect(path).toBeAttached({ timeout: 90_000 });
    const route = async () => (await path.getAttribute("d")) ?? "";

    // 区間・曲がり角・端の取っ手のどれも、動かすと経路が変わり、保存した経路が読み直しても残る
    for (const [title, dx, dy] of [
      ["Drag segment (double click to add bends)", 40, 40],
      ["Drag bend (double click to remove)", 30, 30],
      ["Drag the end to any point on the card edge", 0, 12],
    ] as const) {
      const before = await route();
      await select(page, edge);
      const saved = page.waitForResponse(
        (r) =>
          r.request().method() === "POST" &&
          (r.request().postData() ?? "").includes("set_view_edge"),
      );
      await drag(page, page.getByTitle(title, { exact: true }).nth(1), dx, dy);
      const response = await saved;
      expect(response.ok(), title).toBe(true);
      const corners: [number, number][] = response
        .request()
        .postDataJSON()
        .ops[0].edge.points.slice(1, -1);
      expect(corners.length, title).toBeGreaterThan(0);

      // ページごと読み直す。次の編集も新しい revision で始まる（画面の中の読み直しを待たずに続けると衝突で弾かれる）
      await page.reload();
      await expect(path).toBeAttached({ timeout: 90_000 });
      const after = await route();
      expect(after, title).not.toBe(before);
      // 端のつなぎ直し（followEnds）で端子の描画のずれぶん動くことがあるので、4 px までの差は同じとみなす
      const drawn = [...after.matchAll(/L (\S+) (\S+)/g)].map((m) => [Number(m[1]), Number(m[2])]);
      // 線の順にたどって、保存した曲がり角が同じ並びで出てくることを見る
      let from = 0;
      for (const [x, y] of corners) {
        const at = drawn.findIndex(
          ([u = 0, v = 0], i) => i >= from && Math.abs(u - x) <= 4 && Math.abs(v - y) <= 4,
        );
        expect(at, `${title}: ${x},${y} in ${JSON.stringify(drawn)}`).not.toBe(-1);
        from = at + 1;
      }
    }
  });
});

test("system diagram: nothing else is moved while a rerouted line is being saved", async ({
  page,
}) => {
  await withProject(async ({ url }) => {
    await page.goto(url);
    await page.locator('#app-sidebar a[href="/design/diagram"]').click();
    const edge = page.locator('.react-flow__edge[data-id="CAN_BUS#1"]');
    await expect(edge.locator("path.react-flow__edge-path")).toBeAttached({ timeout: 90_000 });
    const card = page.locator('.react-flow__node[data-id="card:OBC"]');
    const name = card.getByTitle("OBC", { exact: true });
    const at = () => card.evaluate((el) => (el as HTMLElement).style.transform);
    await expect(card).toHaveClass(/draggable/);

    // 経路は保存できたが、新しい設計をまだ読めていないところで止める
    let release = () => {};
    const released = new Promise<void>((resolve) => {
      release = resolve;
    });
    await page.route("**/api/v1/design", async (route) => {
      await released;
      await route.continue();
    });
    const answers: number[] = [];
    page.on("response", (r) => {
      if (r.url().endsWith("/api/v1/ops")) answers.push(r.status());
    });
    await select(page, edge);
    const segment = page.getByTitle("Drag segment (double click to add bends)", { exact: true });
    await drag(page, segment.nth(1), 40, 40);
    await expect.poll(() => answers).toEqual([200]);

    // その間はカードを動かせない（送ると、前の設計を元にした編集として弾かれる）
    const before = await at();
    await expect(card).not.toHaveClass(/draggable/);
    await drag(page, name, -60, -40);
    expect(await at()).toBe(before);
    expect(answers).toEqual([200]);

    // 新しい設計を描いたら動かせて、保存できる
    release();
    await expect(card).toHaveClass(/draggable/);
    await drag(page, name, -60, -40);
    await expect.poll(() => answers).toEqual([200, 200]);
    await expect.poll(at).not.toBe(before);
  });
});
