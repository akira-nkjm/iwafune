import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { expect, type Locator, type Page, test } from "@playwright/test";
import { settled } from "./mouse";
import { withProject } from "./project";

test.use({ viewport: { width: 1600, height: 1000 }, locale: "en-US" });

/** 親の枠からの相対の位置と、大きさ（ノードの transform は図の原点からの位置） */
async function boxOf(page: Page, node: Locator, parent: string) {
  const at = (n: Locator) =>
    n.evaluate((el) => {
      const m = new DOMMatrix((el as HTMLElement).style.transform);
      return { x: m.e, y: m.f, w: (el as HTMLElement).offsetWidth };
    });
  const [self, frame] = [
    await at(node),
    await at(page.locator(`.react-flow__node[data-id="${parent}"]`)),
  ];
  return { x: self.x - frame.x, y: self.y - frame.y, w: self.w };
}

async function openDiagram(page: Page, url: string) {
  await page.goto(url);
  await page.locator('#app-sidebar a[href="/design/diagram"]').click();
  await expect(page.locator(".react-flow__node-card").first()).toBeVisible({ timeout: 90_000 });
}

/** カードの名前のあたりを持って動かす（端子を持つと線を引いてしまう） */
async function drag(page: Page, card: Locator, name: string, dx: number, dy: number) {
  const at = await card.getByTitle(name, { exact: true }).boundingBox();
  if (!at) throw new Error(`${name} is not visible`);
  const [x, y] = [at.x + at.width / 2, at.y + at.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y + dy, { steps: 8 });
  await page.mouse.up();
}

test("system diagram: a folded assembly and a folded group can be moved, and open where they were put", async ({
  page,
}) => {
  await withProject(async ({ dir, url, cli }) => {
    // 同種をまとめると 1 枚だけになる枠は外れるので、別の部品を足して枠を残す
    cli("part", "add", "SS_BOX", "--kind", "structure", "--group", "SS");
    // 手で決めた大きさは、たたんだカードを動かしても残る
    cli("view", "set", "electrical", "SS", "--pos", "40,60", "--width", "700", "--height", "400");
    await openDiagram(page, url);
    const saved = () => readFile(join(dir, "view", "electrical.toml"), "utf8");

    const cases = [
      {
        id: "SAP_PY",
        parent: "group:power",
        open: page.locator('.react-flow__node[data-id="card:SAP_PY"]'),
        fold: "Fold this assembly",
        unfold: "Unfold this assembly",
      },
      {
        id: "SS",
        parent: "group:aocs",
        open: page.locator('.react-flow__node[data-id="group:SS"]'),
        fold: "Fold this group",
        unfold: "Unfold this group",
      },
    ];
    for (const c of cases) {
      const card = page.locator(`.react-flow__node[data-id="card:${c.id}"]`);
      await c.open.getByRole("button", { name: c.fold }).click();
      const unfold = card.getByRole("button", { name: c.unfold });
      await expect(unfold).toBeVisible({ timeout: 90_000 });
      await expect(card).toContainText(/\d+ parts?/);
      const before = await boxOf(page, card, c.parent);
      expect(before.w).toBe(150);

      // 縮んだ枠の中で動かせる向きへ動かす
      const name = (await card.locator("span[title]").first().getAttribute("title")) ?? "";
      const old = await saved().catch(() => "");
      await drag(page, card, name, before.x > 60 ? -30 : 30, before.y > 60 ? -30 : 30);
      await expect.poll(saved).not.toBe(old);
      const moved = await boxOf(page, card, c.parent);
      expect([moved.x, moved.y]).not.toEqual([before.x, before.y]);
      expect(moved.w).toBe(150);

      // 読み直しても、たたんだまま同じ場所にある
      await page.reload();
      await expect(unfold).toBeVisible({ timeout: 90_000 });
      const reloaded = await boxOf(page, card, c.parent);
      expect(Math.abs(reloaded.x - moved.x)).toBeLessThanOrEqual(5);
      expect(Math.abs(reloaded.y - moved.y)).toBeLessThanOrEqual(5);

      // 開いた枠の左上は、たたんだカードを置いた所
      await unfold.click();
      await expect(c.open.getByRole("button", { name: c.fold })).toBeVisible({ timeout: 90_000 });
      const opened = await boxOf(page, c.open, c.parent);
      expect([opened.x, opened.y]).toEqual([reloaded.x, reloaded.y]);
      expect(opened.w).toBeGreaterThan(150);
    }
    expect(await saved()).toMatch(/^SS\s+= \{.*w = 700, h = 400/m);
  });
});

test("system diagram: positions can be reset only after a move is saved, and a refused move is undone", async ({
  page,
}) => {
  await withProject(async ({ dir, url, cli }) => {
    await openDiagram(page, url);
    const saved = () => readFile(join(dir, "view", "electrical.toml"), "utf8").catch(() => "");
    await page
      .locator('.react-flow__node[data-id="card:SAP_PY"]')
      .getByRole("button", { name: "Fold this assembly" })
      .click();
    const card = page.locator('.react-flow__node[data-id="card:SAP_PY"]');
    await expect(card.getByRole("button", { name: "Unfold this assembly" })).toBeVisible({
      timeout: 90_000,
    });
    // 保存が済む前の画面を見るため、編集を遅らせて送る
    const answers: number[] = [];
    let answer = () => {};
    let hold = Promise.resolve();
    await page.route("**/api/v1/ops", async (route) => {
      await Promise.all([hold, new Promise((resolve) => setTimeout(resolve, 1000))]);
      await route.continue();
    });
    page.on("response", (r) => {
      if (r.url().endsWith("/api/v1/ops")) answers.push(r.status());
    });
    const name = (await card.locator("span[title]").first().getAttribute("title")) ?? "";
    const before = await boxOf(page, card, "group:power");
    const move = () => drag(page, card, name, before.x > 60 ? -20 : 20, 0);
    const reset = page.getByRole("button", { name: "Reset positions", exact: true });

    // 移動を保存している間は押せず、済んだら読み直さなくても押せる
    await move();
    await expect(reset).toBeDisabled();
    expect(answers).toEqual([]);
    await reset.click();
    await expect.poll(() => answers, { timeout: 15_000 }).toEqual([200, 200]);
    await expect.poll(saved).not.toMatch(/^SAP_PY\b/m);
    await expect.poll(() => boxOf(page, card, "group:power")).toEqual(before);

    // 外の CLI で設計が進んでいると弾かれ、カードも線も元に戻る
    await expect(reset).toBeEnabled();
    const lines = () =>
      page
        .locator(".react-flow__edge-path")
        .evaluateAll((all) => all.map((p) => p.getAttribute("d")));
    // ノードを置き直すと、React Flow は端子を測り直すまで線を DOM から外す（次の描画までの間）。その間の空の一覧と
    // 比べないように、線が揃うまで待つ
    await expect.poll(async () => (await lines()).length).toBeGreaterThan(0);
    const drawn = await settled(lines);
    expect(drawn).not.toEqual([]);
    cli("case", "set", "e2e_external", "--mode", "NOMINAL");
    // 動かした線を確かめるまで、弾く返事を待たせる
    hold = new Promise((resolve) => {
      answer = resolve;
    });
    await move();
    await expect
      .poll(async () => {
        const now = await lines();
        return now.length === drawn.length && now.some((d, i) => d !== drawn[i]);
      })
      .toBe(true);
    expect(answers).toEqual([200, 200]);
    answer();
    await expect.poll(() => answers, { timeout: 15_000 }).toEqual([200, 200, 409]);
    await expect(page.getByText("The design changed", { exact: false }).first()).toBeVisible();
    await expect.poll(() => boxOf(page, card, "group:power")).toEqual(before);
    await expect.poll(lines).toEqual(drawn);
    expect(await saved()).not.toMatch(/^SAP_PY\b/m);
  });
});

const transform = (n: Locator) => n.evaluate((el) => (el as HTMLElement).style.transform);

test("system diagram: nothing else is moved while a move is being saved, and a refused one is undone", async ({
  page,
}) => {
  await withProject(async ({ dir, url }) => {
    await openDiagram(page, url);
    const card = page.locator('.react-flow__node[data-id="card:SAP_PY"]');
    const frame = page.locator('.react-flow__node[data-id="group:power"]');
    await card.getByRole("button", { name: "Fold this assembly" }).click();
    await expect(card.getByRole("button", { name: "Unfold this assembly" })).toBeVisible({
      timeout: 90_000,
    });
    // 枠の移動の返事を待たせてから、設計は変えずに弾く（revision は同じまま）
    let refuse = () => {};
    const held = new Promise<void>((resolve) => {
      refuse = resolve;
    });
    let sent = 0;
    await page.route("**/api/v1/ops", async (route) => {
      sent += 1;
      await held;
      await route.fulfill({
        status: 500,
        json: { code: "io", message: "disk full", diagnostics: [] },
      });
    });
    const [frameAt, cardAt] = [await transform(frame), await transform(card)];
    const box = await frame.boundingBox();
    if (!box) throw new Error("the frame is not visible");
    await page.mouse.move(box.x + 30, box.y + 10);
    await page.mouse.down();
    await page.mouse.move(box.x + 70, box.y + 50, { steps: 8 });
    await page.mouse.up();
    await expect.poll(() => sent).toBe(1);
    const movedAt = await transform(frame);
    expect(movedAt).not.toBe(frameAt);

    // 枠を保存している間は、中のカードも、つかんだ図の全体も動かない
    const name = (await card.locator("span[title]").first().getAttribute("title")) ?? "";
    const viewport = page.locator(".react-flow__viewport");
    const [waitingAt, viewAt] = [await transform(card), await transform(viewport)];
    await drag(page, card, name, 20, 20);
    expect(await transform(card)).toBe(waitingAt);
    expect(await transform(viewport)).toBe(viewAt);
    expect(sent).toBe(1);

    // 弾かれたら枠も中のカードも元に戻り、またカードを動かせる
    refuse();
    await expect.poll(() => transform(frame)).toBe(frameAt);
    expect(await transform(card)).toBe(cardAt);
    await page.unroute("**/api/v1/ops");
    const { x, y } = await boxOf(page, card, "group:power");
    await drag(page, card, name, x > 60 ? -20 : 20, y > 60 ? -20 : 20);
    await expect
      .poll(() => readFile(join(dir, "view", "electrical.toml"), "utf8").catch(() => ""))
      .toMatch(/^SAP_PY\b/m);
    expect(await transform(frame)).toBe(frameAt);
    await expect(card).toHaveClass(/draggable/);

    // いまの設計と同じで何も書かれなかった移動は、終わったら残らない
    let changed: { path: string }[] = [];
    await page.route("**/api/v1/ops", (route) =>
      route.fulfill({ json: { cli: [], changed, diagnostics: [] } }),
    );
    const savedAt = await transform(card);
    const now = await boxOf(page, card, "group:power");
    await drag(page, card, name, now.x > 60 ? -20 : 20, 0);
    await expect.poll(() => transform(card)).toBe(savedAt);
    await expect(card).toHaveClass(/draggable/);
    // 書けたのに新しい設計を読めなかった移動は、描いたまま残る。どちらのあとも、図を動かせる
    changed = [{ path: "view/electrical.toml" }];
    await drag(page, card, name, now.x > 60 ? -20 : 20, 0);
    await expect(page.getByRole("button", { name: "Reset positions", exact: true })).toBeEnabled();
    await expect(card).toHaveClass(/draggable/);
    expect(await transform(card)).not.toBe(savedAt);
    await page.unroute("**/api/v1/ops");
    let answer = () => {};
    const waiting = new Promise<void>((resolve) => {
      answer = resolve;
    });
    await page.route("**/api/v1/ops", async (route) => {
      await waiting;
      await route.continue();
    });
    const other = page.waitForRequest((r) => r.url().endsWith("/api/v1/ops"));
    await page.getByRole("button", { name: "Reset positions and wires" }).click();
    await other;
    await expect(page.getByRole("button", { name: "Reset positions", exact: true })).toBeDisabled();
    // 別の編集を送っている間は、図を動かせない（動かしても版ずれで弾かれる）。済んだら動かせる
    await expect(card).not.toHaveClass(/draggable/);
    answer();
    await expect(card).toHaveClass(/draggable/);
  });
});

test("system diagram: a move is undone, not saved, if the diagram changes under it", async ({
  page,
}) => {
  await withProject(async ({ dir, url }) => {
    await openDiagram(page, url);
    const card = page.locator('.react-flow__node[data-id="card:PCDU"]');
    let sent = 0;
    page.on("request", (r) => {
      if (r.url().endsWith("/api/v1/ops")) sent += 1;
    });
    const name = (await card.locator("span[title]").first().getAttribute("title")) ?? "";
    const grip = await card.getByTitle(name, { exact: true }).boundingBox();
    if (!grip) throw new Error("the card is not visible");
    const [x, y] = [grip.x + grip.width / 2, grip.y + grip.height / 2];
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + 20, y + 20, { steps: 8 });
    // カードをつかんだまま、別の組立品をたたむ（設計は変わらず、図だけが変わる）
    await page
      .locator('.react-flow__node[data-id="card:SAP_PY"]')
      .getByRole("button", { name: "Fold this assembly" })
      .dispatchEvent("click");
    await expect(page.getByRole("button", { name: "Unfold this assembly" })).toBeVisible({
      timeout: 90_000,
    });
    await page.mouse.move(x + 30, y + 30, { steps: 4 });
    const heldAt = await transform(card);
    await page.mouse.up();

    await expect(page.getByText("so the move was undone", { exact: false })).toBeVisible();
    await expect.poll(() => transform(card)).not.toBe(heldAt);
    expect(sent).toBe(0);
    expect(await readFile(join(dir, "view", "electrical.toml"), "utf8").catch(() => "")).toBe("");
  });
});
