import { expect, test } from "@playwright/test";
import { withProject } from "./project";

test.use({ locale: "en-US" });

test("system diagram: wires of a net without a hub start at its junction", async ({ page }) => {
  // ネットを変えるので、ほかのテストと共有しないプロジェクトを使う
  await withProject(async ({ url, cli }) => {
    // 太陽電池のネットから、線の中心になる PCDU を外す。残りは太陽電池だけで中心が無いので、分岐点が描かれる
    cli("net", "disconnect", "PCDU.SA");
    cli("net", "disconnect", "RW_X.PWR");

    await page.goto(url);
    await page.locator('#app-sidebar a[href="/design/diagram"]').click();
    const junction = page.locator('.react-flow__node[data-id="junction:SA_BUS"]');
    await expect(junction).toBeAttached({ timeout: 90_000 });
    const wires = page.locator('.react-flow__edge[data-id^="SA_BUS#"] path.react-flow__edge-path');
    await expect.poll(() => wires.count()).toBeGreaterThan(2);
    // 線の始点は、配置が決めた点（12 px のノードの中心。JUNCTION_ANCHOR）と一致する。画面で測った点が
    // これとずれると、線が自動配置の経路から外れ、合流する所に余分な段やはみ出しができる
    const [x, y] = await junction.evaluate((el) => {
      const m = new DOMMatrix(getComputedStyle(el).transform);
      return [m.e + 6, m.f + 6] as const;
    });
    for (const d of await wires.evaluateAll((els) => els.map((el) => el.getAttribute("d") ?? ""))) {
      const start = /^M (\S+) (\S+)/.exec(d);
      expect(Math.abs(Number(start?.[1]) - x), d).toBeLessThanOrEqual(1);
      expect(Math.abs(Number(start?.[2]) - y), d).toBeLessThanOrEqual(1);
    }
    // 点は線の枝分かれする所（3 方向以上に線が出る所）にあり、カードにも線にも隠れない
    const headings = await wires.evaluateAll((els) =>
      els.map((el) => {
        const path = el as SVGPathElement;
        const [a, b] = [path.getPointAtLength(0), path.getPointAtLength(4)];
        return `${Math.round((b.x - a.x) / 4)},${Math.round((b.y - a.y) / 4)}`;
      }),
    );
    expect(new Set(headings).size, headings.join(" ")).toBeGreaterThanOrEqual(3);
    const center = async () => {
      const b = await junction.boundingBox();
      if (!b) throw new Error("junction is not drawn");
      return [b.x + b.width / 2, b.y + b.height / 2] as const;
    };
    const onTop = () =>
      expect
        .poll(async () =>
          junction.evaluate(
            (el, [cx, cy]) => el.contains(document.elementFromPoint(cx, cy)),
            await center(),
          ),
        )
        .toBe(true);
    await onTop();
    // 端のカードを選んで、そこへの線が手前に上がっても隠れない
    const cell = page.locator('.react-flow__node[data-id="card:SP_MX"]');
    const pick = async () => {
      await cell.click();
      await expect(cell).toHaveClass(/selected/);
      await onTop();
    };
    await pick();

    // 組立品をたたむと、線の端がみな電源の枠に入り、分岐点も枠の中に入る。それでも線より手前で、押すとネットを選ぶ
    const panel = page.locator('.react-flow__node[data-id="card:SAP_PY"]');
    await panel.getByRole("button", { name: "Fold this assembly" }).click();
    await expect(panel.getByRole("button", { name: "Unfold this assembly" })).toBeVisible({
      timeout: 90_000,
    });
    await onTop();
    await pick();
    await page.mouse.click(...(await center()));
    await expect(page.getByText("Member ports", { exact: false })).toBeVisible();

    // 線の無いポートを点に落とすと、そのネットに入る
    const wheel = page.locator('.react-flow__node[data-id="card:RW_X"]');
    await wheel.getByRole("button", { name: "1 port without a line" }).click();
    await wheel.locator('[data-handleid="card:RW_X::PWR"]').hover();
    await page.mouse.down();
    await page.mouse.move(...(await center()), { steps: 10 });
    await page.mouse.up();
    await expect.poll(() => cli("net", "ls")).toMatch(/SA_BUS .*RW_X\.PWR/);
  });
});
