import { expect, test } from "@playwright/test";
import { withProject } from "./project";

test("system diagram: wires of a net without a hub start at its junction", async ({ page }) => {
  // ネットを変えるので、ほかのテストと共有しないプロジェクトを使う
  await withProject(async ({ url, cli }) => {
    // 太陽電池のネットから、線の中心になる PCDU を外す。残りは太陽電池だけで中心が無いので、分岐点が描かれる
    cli("net", "disconnect", "PCDU.SA");

    await page.goto(url);
    await page.locator('#app-sidebar a[href="/design/diagram"]').click();
    const junction = page.locator('.react-flow__node[data-id="junction:SA_BUS"]');
    await expect(junction).toBeAttached({ timeout: 90_000 });
    const wires = page.locator('.react-flow__edge[data-id^="SA_BUS#"] path.react-flow__edge-path');
    await expect.poll(() => wires.count()).toBeGreaterThan(2);
    // 線の始点は、配置が決めた点（12 px の丸の右端の中ほど。JUNCTION_ANCHOR）と一致する。画面で測った点が
    // これとずれると、線が自動配置の経路から外れ、合流する所に余分な段やはみ出しができる
    const [x, y] = await junction.evaluate((el) => {
      const m = new DOMMatrix(getComputedStyle(el).transform);
      return [m.e + 12, m.f + 6] as const;
    });
    for (const d of await wires.evaluateAll((els) => els.map((el) => el.getAttribute("d") ?? ""))) {
      const start = /^M (\S+) (\S+)/.exec(d);
      expect(Math.abs(Number(start?.[1]) - x), d).toBeLessThanOrEqual(1);
      expect(Math.abs(Number(start?.[2]) - y), d).toBeLessThanOrEqual(1);
    }
  });
});
