import { expect, type Locator, test } from "@playwright/test";
import { withProject } from "./project";

test("system diagram: ports of a merged line and ports without a line show dots only while connecting", async ({
  page,
}) => {
  // 部品とネットを足すので、ほかのテストと共有しないプロジェクトを使う
  await withProject(async ({ url, cli }) => {
    for (const id of ["DRIVE", "CONV"])
      cli("part", "add", id, "--kind", "structure", "--group", "power");
    for (const ch of ["1", "2"]) {
      cli("net", "add", `CH${ch}`, "--kind", "power");
      cli("net", "connect", `DRIVE.CH${ch}_OUT`, `CH${ch}`);
      cli("net", "connect", `CONV.CH${ch}_IN`, `CH${ch}`);
    }
    // まだどこにもつないでいないポート（ドラッグの始まり）
    cli("net", "disconnect", "RW_X.DATA");
    // 相手のいないネットにつないだだけのポート（未接続と同じ見え方）
    cli("net", "add", "SPARE_NET", "--kind", "power");
    cli("net", "connect", "DRIVE.SPARE", "SPARE_NET");

    await page.goto(url);
    await page.locator('#app-sidebar a[href="/design/diagram"]').click();
    const drive = page.locator('.react-flow__node[data-id="card:DRIVE"]');
    await expect(drive).toBeAttached({ timeout: 90_000 });
    const dot = (port: string) => drive.locator(`[data-handleid="card:DRIVE::${port}"]`);
    await expect(dot("CH1_OUT")).toHaveCount(1);
    await expect(dot("SPARE")).toHaveCount(0);
    await expect(drive.getByRole("button", { name: "1 port without a line" })).toHaveText("+1");
    await expect(dot("CH2_OUT")).toHaveCount(0);
    await expect(page.getByText(/^CH1_OUT[,\n]CH2_OUT$/)).toBeAttached();

    // 線の無いポートは点を描かず、数だけ出す。印を押すと名前の一覧が開く
    const wheel = page.locator('.react-flow__node[data-id="card:RW_X"]');
    await expect(wheel.locator('[data-handleid="card:RW_X::DATA"]')).toHaveCount(0);
    await page.keyboard.press("0"); // 図の全体を画面に収める
    await wheel.getByRole("button", { name: "1 port without a line" }).click();
    const row = wheel.locator('[data-handleid="card:RW_X::DATA"]');
    await expect(row).toHaveText("DATA");

    // 一覧の行からつなぐドラッグの間だけ、まとめたポートと線の無いポートの点が出る
    const middle = async (port: Locator) => {
      const b = await port.boundingBox();
      if (!b) throw new Error("Expected a visible port");
      return [b.x + b.width / 2, b.y + b.height / 2] as const;
    };
    const drag = async () => {
      const [x, y] = await middle(row);
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x + 60, y + 60, { steps: 5 });
      await expect(dot("CH2_OUT")).toHaveCount(1);
      await expect(dot("SPARE")).toHaveCount(1);
    };
    const before = await drive.boundingBox();
    await drag();
    expect(await drive.boundingBox()).toEqual(before);
    await page.mouse.up();
    await expect(dot("CH2_OUT")).toHaveCount(0);
    await expect(dot("SPARE")).toHaveCount(0);

    // まとめたポートの点へ落とすと、そのポートのネットに加わる
    await drag();
    await page.mouse.move(...(await middle(dot("CH2_OUT"))), { steps: 10 });
    await page.mouse.up();
    await expect.poll(() => cli("net", "ls")).toMatch(/CH2 .*RW_X\.DATA/);
    await expect(dot("CH2_OUT")).toHaveCount(0);

    // 電源の層を消すと線も名前も消えるので、まとめていたポートの端子を戻す
    const layers = page.getByText("Layers", { exact: true }).locator("..");
    await layers.getByRole("button", { name: "Power", exact: true }).click();
    await expect(page.getByText(/^CH1_OUT[,\n]CH2_OUT$/)).toHaveCount(0);
    await expect(dot("CH1_OUT")).toHaveCount(1);
    await expect(dot("CH2_OUT")).toHaveCount(1);
  });
});
