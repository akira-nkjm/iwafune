import { expect, test } from "@playwright/test";
import { withProject } from "./project";

test("system diagram: ports of a merged line leave no bare dot, unconnected ports keep theirs", async ({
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
    // 相手のいないネットにつないだだけのポート（未接続と同じ見え方）
    cli("net", "add", "SPARE_NET", "--kind", "power");
    cli("net", "connect", "DRIVE.SPARE", "SPARE_NET");

    await page.goto(url);
    await page.locator('#app-sidebar a[href="/design/diagram"]').click();
    const drive = page.locator('.react-flow__node[data-id="card:DRIVE"]');
    await expect(drive).toBeAttached({ timeout: 90_000 });
    const dot = (port: string) => drive.locator(`[data-handleid="card:DRIVE::${port}"]`);
    await expect(dot("CH1_OUT")).toHaveCount(1);
    await expect(dot("SPARE")).toHaveCount(1);
    await expect(dot("CH2_OUT")).toHaveCount(0);
    await expect(page.getByText(/^CH1_OUT[,\n]CH2_OUT$/)).toBeAttached();

    // 電源の層を消すと線も名前も消えるので、まとめていたポートの端子を戻す
    const layers = page.getByText("Layers", { exact: true }).locator("..");
    await layers.getByRole("button", { name: "Power", exact: true }).click();
    await expect(page.getByText(/^CH1_OUT[,\n]CH2_OUT$/)).toHaveCount(0);
    await expect(dot("CH1_OUT")).toHaveCount(1);
    await expect(dot("CH2_OUT")).toHaveCount(1);
  });
});
