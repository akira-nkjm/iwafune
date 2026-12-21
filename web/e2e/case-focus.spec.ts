import { expect } from "@playwright/test";
import { test } from "./fixtures";

// 解析ケースの名前の変更・削除のあと、フォーカスが文書の先頭へ戻らず、行の操作ボタンに移ること。
// 行は ID をキーにするので、操作した行（ダイアログを開いたボタン）は消える。
test("after renaming or removing a case, focus moves to a row action", async ({
  page,
  gui,
  project,
}) => {
  // 最初の読み込みの要求が終わってから読み直す（途中で読み直すと、読み込み中の要求が中断として数えられる）
  await gui.open(gui.sidebar.getByTestId("nav-cases"));
  project.cli("case", "set", "e2e_focus_a", "--label", "Focus A");
  project.cli("case", "set", "e2e_focus_b", "--label", "Focus B");
  await page.reload();
  await expect(gui.main.getByRole("heading", { level: 1 })).toBeVisible({ timeout: 90_000 });
  const dialog = page.getByRole("dialog");
  const rowAction = (id: string) => gui.main.getByRole("button", { name: `Rename case ${id}` });

  await rowAction("e2e_focus_a").click();
  await dialog.locator("input").fill("e2e_focus_c");
  await dialog.locator('button[type="submit"]').click();
  await expect(dialog).toHaveCount(0);
  await expect(rowAction("e2e_focus_c")).toBeFocused();

  await gui.main.getByRole("button", { name: "Remove case e2e_focus_c" }).click();
  await dialog.locator('button[type="submit"]').click();
  await expect(dialog).toHaveCount(0);
  await expect(
    gui.main.getByRole("button", { name: /^Rename case / }).and(page.locator(":focus")),
  ).toHaveCount(1);
  await expect(page.locator("body")).not.toBeFocused();
});
