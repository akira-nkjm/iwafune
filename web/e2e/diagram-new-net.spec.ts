import { expect, type Locator, test } from "@playwright/test";
import { withProject } from "./project";

test.use({ locale: "en-US" });

test("system diagram: a new net is not made from ports picked before the design changed", async ({
  page,
}) => {
  await withProject(async ({ url, cli }) => {
    cli("net", "add", "TEMP_NET", "--kind", "data");
    // どちらの端もどのネットにも入っていないポートにする
    cli("net", "disconnect", "RW_Y.DATA");
    cli("net", "disconnect", "RW_X.DATA");
    // 同じつながりのホイールは 1 枚にまとまるので、RW_Y だけ電源も外して別のカードにする
    cli("net", "disconnect", "RW_Y.PWR");

    await page.goto(url);
    await page.locator('#app-sidebar a[href="/design/diagram"]').click();
    const wheel = page.locator('.react-flow__node[data-id="card:RW_X"]');
    await expect(wheel).toBeAttached({ timeout: 90_000 });
    await page.keyboard.press("0"); // 図の全体を画面に収める
    const middle = async (port: Locator) => {
      const b = await port.boundingBox();
      if (!b) throw new Error("Expected a visible port");
      return [b.x + b.width / 2, b.y + b.height / 2] as const;
    };
    const dialog = page.getByRole("dialog").filter({ has: page.locator("#net-id") });
    const confirm = dialog.locator('button[type="submit"]');
    const connect = async () => {
      const row = wheel.locator('[data-handleid="card:RW_X::DATA"]');
      if ((await row.count()) === 0)
        await wheel.getByRole("button", { name: "1 port without a line" }).click();
      const [x, y] = await middle(row);
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x + 60, y + 60, { steps: 5 });
      const dot = page.locator('[data-handleid="card:RW_Y::DATA"]');
      await expect(dot).toHaveCount(1);
      await page.mouse.move(...(await middle(dot)), { steps: 10 });
      await page.mouse.up();
      await expect(dialog).toBeVisible();
    };

    await connect();
    await expect(confirm).toBeEnabled({ timeout: 60_000 });
    // 開いている間に外の CLI で片方の端子がほかのネットに入る。次の検査で読み直し、確定できなくなる
    cli("net", "connect", "RW_Y.DATA", "TEMP_NET");
    await dialog.locator("#net-id").fill("E2E_NET");
    await expect(dialog.getByText("The design has changed", { exact: false })).toBeVisible({
      timeout: 60_000,
    });
    await expect(confirm).toBeDisabled();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    expect(cli("net", "ls")).toMatch(/TEMP_NET .*RW_Y\.DATA/);

    // 端子が空いてから繋ぎ直せば、新しいネットができる
    cli("net", "disconnect", "RW_Y.DATA");
    await page.reload();
    await expect(wheel).toBeAttached({ timeout: 90_000 });
    await page.keyboard.press("0");
    await connect();
    await dialog.locator("#net-id").fill("E2E_NET");
    await expect(confirm).toBeEnabled({ timeout: 60_000 });
    await confirm.click();
    await expect(dialog).toHaveCount(0);
    expect(cli("net", "ls")).toMatch(/E2E_NET .*RW_Y\.DATA/);
  });
});
