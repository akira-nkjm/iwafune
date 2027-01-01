import { expect, test } from "@playwright/test";
import { withProject } from "./project";

test.use({ viewport: { width: 1400, height: 900 }, locale: "en-US" });

test("system diagram: the regulation and the remarks of a net are written and removed", async ({
  page,
}) => {
  // ネットのファイルを書き換えるので、ほかのテストと共有しないプロジェクトを使う
  await withProject(async ({ url }) => {
    await page.goto(url);
    await page.locator('#app-sidebar a[href="/design/diagram"]').click();
    const line = page.locator('.react-flow__edge[data-id^="P12V"]').first();
    await expect(line).toBeAttached({ timeout: 90_000 });
    await line.dispatchEvent("click");

    // 保存の返事を待ってから開き直す（待たずに開き直すと、送る前の編集が消える。続けて書くと、読み直しの前の revision で衝突する）
    const save = async (edit: () => Promise<unknown>) => {
      const saved = page.waitForResponse(
        (r) => r.request().method() === "POST" && r.url().endsWith("/api/v1/ops"),
      );
      await edit();
      expect((await saved).ok()).toBe(true);
      await page.reload();
      await expect(line).toBeAttached({ timeout: 90_000 });
      await line.dispatchEvent("click");
    };
    const write = async (text: string) => {
      await remarks.fill(text);
      await remarks.press("Enter");
    };

    const regulation = page.getByLabel("Regulation", { exact: true });
    const remarks = page.getByLabel("Remarks", { exact: true });
    await expect(regulation).toHaveValue("");
    await save(() => regulation.selectOption({ label: "Unregulated" }));
    await expect(regulation).toHaveValue("false");
    await save(() => write("Off in safe mode"));
    await expect(regulation).toHaveValue("false");
    await expect(remarks).toHaveValue("Off in safe mode");

    // 空にすると、フィールドが消える
    await save(() => write(""));
    await expect(remarks).toHaveValue("");
    await save(() => regulation.selectOption(""));
    await expect(regulation).toHaveValue("");
  });
});
