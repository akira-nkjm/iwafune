import { expect, test } from "@playwright/test";
import { withProject } from "./project";

test.use({ viewport: { width: 1400, height: 900 }, locale: "en-US" });

test("long part names stay inside the diagram cards", async ({ page }) => {
  // 部品を改名するので、ほかのテストと共有しないプロジェクトを使う
  await withProject(async ({ url, cli }) => {
    // 同種 4 枚をまとめたカード（SAP2_PANEL1_FRONT ×4）、折り返せる 1 枚、2 行にも収まらない 1 枚
    for (const n of [1, 2, 3, 4]) cli("part", "rename", `CELL_MOD_${n}`, `SAP2_PANEL1_FRONT_${n}`);
    cli("part", "rename", "STT", "STAR_TRACKER_MINUS_Y");
    const tooLong = "UHFTRANSCEIVERWITHAVERYLONGNAMEANDNOSEPARATORATALL";
    cli("part", "rename", "UHF_TRX", tooLong);
    // 高さを 2 行ぶんより低く書いたカード。折り返さずに省略し、カタログの行も潰さない
    const low = "ONBOARD_COMPUTER_MAIN_UNIT";
    cli("part", "rename", "OBC", low);
    // 組立品の見出しは 1 行のまま省略する（中のカードの上に重ねない）
    const assembly = "SOLAR_ARRAY_PADDLE_ON_THE_PLUS_Y_SIDE";
    cli("part", "rename", "SAP_PY", assembly);
    cli("view", "set", "electrical", low, "--pos", "20,40", "--height", "40");

    await page.goto(url);
    await page.locator('#app-sidebar a[href="/design/diagram"]').click();
    const nodes = page.locator(".react-flow__node-card");
    await expect(nodes.first()).toBeVisible({ timeout: 90_000 });
    await page.evaluate(() => document.fonts.ready);

    const card = (name: string) => nodes.filter({ has: page.getByTitle(name, { exact: true }) });
    await expect(card("SAP2_PANEL1_FRONT")).toContainText("×4");
    for (const name of ["SAP2_PANEL1_FRONT", "STAR_TRACKER_MINUS_Y", tooLong, low]) {
      await expect(card(name)).toHaveCount(1);
      // 文字の描かれる範囲で比べる（要素の箱は、はみ出した文字を含まない）。端子と影は見ない
      const spill = await card(name).evaluate((node) => {
        const outer = node.getBoundingClientRect();
        const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
        const out: string[] = [];
        while (walker.nextNode()) {
          const text = walker.currentNode;
          const clip = text.parentElement?.closest(".truncate, .line-clamp-2");
          const range = document.createRange();
          range.selectNodeContents(text);
          const r = clip?.getBoundingClientRect() ?? range.getBoundingClientRect();
          if (
            r.left < outer.left ||
            r.right > outer.right ||
            r.top < outer.top ||
            r.bottom > outer.bottom
          )
            out.push(text.textContent ?? "");
        }
        return out;
      });
      expect(spill, name).toEqual([]);
    }
    // 2 行に収まる名前は省略しない（行間より字が高いぶんの数 px は数えない。1 行はおよそ 16 px）
    for (const name of ["SAP2_PANEL1_FRONT", "STAR_TRACKER_MINUS_Y"]) {
      const hidden = await page
        .getByTitle(name, { exact: true })
        .evaluate((el) => [el.scrollWidth - el.clientWidth, el.scrollHeight - el.clientHeight]);
      expect(Math.max(...hidden), name).toBeLessThan(8);
    }
    for (const name of [low, assembly]) {
      const rows = await card(name)
        .locator(".truncate")
        .evaluateAll((els) =>
          els.map((el) => ({
            height: el.clientHeight,
            hidden: el.scrollHeight - el.clientHeight,
            overflow: getComputedStyle(el).textOverflow,
          })),
        );
      expect(rows, name).toHaveLength(2);
      for (const { height, hidden, overflow } of rows) {
        expect(height, name).toBeLessThan(20);
        expect(hidden, name).toBeLessThan(4);
        expect(overflow, name).toBe("ellipsis");
      }
    }
    // 収まらない名前は、語の途中でも折り返して 2 行を使い、残りを省略する（1 行のまま横で切れない）
    const long = await page.getByTitle(tooLong, { exact: true }).evaluate((el) => ({
      overflowX: el.scrollWidth - el.clientWidth,
      hiddenY: el.scrollHeight - el.clientHeight,
      lines: Math.round(el.clientHeight / Number.parseFloat(getComputedStyle(el).lineHeight)),
      // 「…」は DOM に現れないので、それを描く CSS を見る
      clamp: getComputedStyle(el).webkitLineClamp,
    }));
    expect(long.overflowX, tooLong).toBeLessThanOrEqual(1);
    expect(long.lines, tooLong).toBe(2);
    expect(long.hiddenY, tooLong).toBeGreaterThan(8);
    expect(long.clamp, tooLong).toBe("2");
  });
});
