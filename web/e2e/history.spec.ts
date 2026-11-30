import { expect } from "@playwright/test";
import type { ValueAnswer } from "../src/api/gen/ValueAnswer";
import { test } from "./fixtures";
import { projectFiles } from "./project";

test("an edit is saved, undone, redone and restored byte for byte", async ({
  page,
  gui,
  project,
}) => {
  const part = "RW_X";
  const key = `${part}.mass`;
  const getMass = () => (JSON.parse(project.cli("--json", "get", key)) as ValueAnswer).value;
  const before = await projectFiles(project.dir);
  const original = getMass();
  const changed = "159 g";

  await gui.open(gui.sidebar.getByTestId("nav-components"));
  await gui.main.locator('a[href$="?view=table"]').click();
  const row = gui.main
    .getByRole("row")
    .filter({ has: page.getByRole("cell", { name: part, exact: true }) });
  await row.click();
  const dialog = page.getByRole("dialog");
  const massCell = dialog.locator('div:has(> span[title="mass"]) > div:nth-child(2)');
  const mass = massCell.getByRole("button");
  await expect(mass).toHaveText(original.display ?? "");
  const input = massCell.getByRole("textbox");
  // 開いた直後の再描画と重なると、クリックが編集の開始に届かないことがある。入力欄が出るまで押し直す。
  await expect(async () => {
    if (!(await input.isVisible())) await mass.click();
    await expect(input).toBeVisible({ timeout: 3_000 });
  }).toPass({ timeout: 60_000 });
  await input.fill(changed);
  // 値の解釈はデバッグビルドで混み合うと遅れるので、プレビューは長めに待つ。
  await expect(input).toHaveAccessibleDescription(/^=/, { timeout: 60_000 });
  await input.press("Enter");

  await expect(mass).toHaveText(changed);
  expect(getMass()).toMatchObject({
    value: { type: "scalar", nominal: { value: 159, unit: "g" } },
  });
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);

  const checkMass = async (display: string | null) => {
    expect(display).not.toBeNull();
    await expect(row.getByRole("cell", { name: display ?? "", exact: true })).toBeVisible();
    expect(getMass().display).toBe(display);
  };
  await page.getByTestId("change-history").click();
  const history = page.locator('[data-slot="popover-content"]');
  const undo = history.getByTestId("undo");
  const redo = history.getByTestId("redo");

  await undo.click();
  await checkMass(original.display);
  await redo.click();
  await checkMass(changed);
  await undo.click();
  await checkMass(original.display);
  expect(await projectFiles(project.dir)).toEqual(before);
});
