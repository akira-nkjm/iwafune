import { expect } from "@playwright/test";
import type { PartView } from "../src/api/gen/PartView";
import { test } from "./fixtures";
import { projectFiles } from "./project";

test.use({ locale: "en-US" });

// ノズルの表と円錐の頂点を画面で直す。どちらも CLI（`fune set`）と同じ文字列として service が読む。
test("nozzles and the cone apex are edited on the component page", async ({
  page,
  gui,
  project,
}) => {
  const cones = () =>
    (JSON.parse(project.cli("--json", "part", "show", "EPT")) as PartView).part.cones;
  const before = await projectFiles(project.dir);
  await gui.open(gui.sidebar.getByTestId("nav-components"));
  await gui.main.locator('a[href$="?view=table"]').click();
  await gui.main
    .getByRole("row")
    .filter({ has: page.getByRole("cell", { name: "EPT", exact: true }) })
    .click();

  // 1 本を保存して undo すると、表は送った行ではなく、戻った値（ノズル無し）を出す
  const button = page.getByRole("button", { name: "EPT.nozzles" });
  const names = page.getByRole("textbox", { name: /Name$/ });
  await button.click();
  await page.getByRole("button", { name: "Add nozzle" }).click();
  await names.fill("undone");
  await page.getByRole("textbox", { name: "undone Exhaust direction" }).fill("0 0 -1");
  await page.getByRole("button", { name: "Apply", exact: true }).click();
  await expect(button).toContainText("undone", { timeout: 60_000 });
  await page.keyboard.press("Control+z");
  await expect(button).not.toContainText("undone", { timeout: 60_000 });
  await button.click();
  await expect(page.getByRole("button", { name: "Add nozzle" })).toBeVisible();
  await expect(names).toHaveCount(0);

  for (const [index, name, values] of [
    [0, "main", { "Exhaust direction": "0 0 -1", "Position (optional)": "20 0 -50 mm" }],
    [1, "canted", { "Exhaust direction": "0 0.6 -0.8", "Half angle (optional)": "12 deg" }],
  ] as const) {
    await page.getByRole("button", { name: "Add nozzle" }).click();
    await names.nth(index).fill(name);
    for (const [column, value] of Object.entries(values))
      await page.getByRole("textbox", { name: `${name} ${column}` }).fill(value);
  }
  await page.getByRole("button", { name: "Apply", exact: true }).click();
  // CLI が読むファイルは、画面が新しい設計を受け取るより先に変わる。古い設計のまま次の欄を直すと版ずれで弾かれるので、
  // 画面の読み直しのあとに出る保存の知らせを待つ（api/ops-apply.ts の onApplied）
  await expect(page.locator("[data-sonner-toast]").filter({ hasText: "canted:" })).toBeVisible({
    timeout: 60_000,
  });
  await expect.poll(() => cones()?.length, { timeout: 60_000 }).toBe(2);
  await expect
    .poll(() => cones()?.find((c) => c.nozzle === "main")?.apex, { timeout: 60_000 })
    .toEqual([0.02, 0, -0.05]);

  const apex = page.getByRole("textbox", { name: "EPT.cone_apex" });
  await apex.fill("0 0 -40 mm");
  await apex.press("Enter");
  // 位置を書いていないノズルだけが、部品の頂点を使う
  await expect
    .poll(() => cones()?.find((c) => c.nozzle === "canted")?.apex, { timeout: 60_000 })
    .toEqual([0, 0, -0.04]);
  expect(cones()?.find((c) => c.nozzle === "main")?.apex).toEqual([0.02, 0, -0.05]);

  await page.keyboard.press("Escape");
  await gui.open(gui.sidebar.getByTestId("nav-layout"));
  for (const name of ["FoV", "Plume"]) {
    const toggle = gui.main.getByRole("button", { name, exact: true });
    await expect(toggle).toHaveAttribute("aria-pressed", "true");
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-pressed", "false");
  }

  // 同じプロジェクトを使うほかのテストのために元へ戻す
  project.cli("unset", "EPT.nozzles");
  project.cli("unset", "EPT.cone_apex");
  expect(await projectFiles(project.dir)).toEqual(before);
});
