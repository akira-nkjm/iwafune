import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { expect, type Locator, type Page, test } from "@playwright/test";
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

test("system diagram: a reset while a move is being saved is refused with a message, and works after it", async ({
  page,
}) => {
  await withProject(async ({ dir, url }) => {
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
    // 保存が済む前に次の操作をするように、編集を遅らせて送る
    const answers: number[] = [];
    await page.route("**/api/v1/ops", async (route) => {
      await new Promise((resolve) => setTimeout(resolve, 1000));
      await route.continue();
    });
    page.on("response", (r) => {
      if (r.url().endsWith("/api/v1/ops")) answers.push(r.status());
    });
    const name = (await card.locator("span[title]").first().getAttribute("title")) ?? "";
    const before = await boxOf(page, card, "group:power");
    await drag(page, card, name, before.x > 60 ? -20 : 20, 0);
    const reset = page.getByRole("button", { name: "Reset positions", exact: true });
    await reset.click();
    expect(answers).toEqual([]);
    await expect.poll(() => [...answers].sort(), { timeout: 15_000 }).toEqual([200, 409]);
    await expect(page.getByText("The design changed", { exact: false }).first()).toBeVisible();
    // 移動は保存されていて、読み直した図に出る
    expect(await saved()).toMatch(/^SAP_PY\b/m);
    await expect.poll(async () => (await boxOf(page, card, "group:power")).x).not.toBe(before.x);
    await page.reload();
    await expect(card).toBeVisible({ timeout: 90_000 });
    await reset.click();
    await expect.poll(() => answers, { timeout: 15_000 }).toHaveLength(3);
    expect(await saved()).not.toMatch(/^SAP_PY\b/m);
  });
});
