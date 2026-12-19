import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { expect } from "@playwright/test";
import type { PartView } from "../src/api/gen/PartView";
import { test } from "./fixtures";
import { projectFiles } from "./project";

test.use({ locale: "en-US" });

// 関節は CLI（`fune part joint`）と同じ文字列を打って足し、直し、外す。書かれたファイルは CLI の結果と同じ。
test("a joint is added, edited and removed on the component page", async ({
  page,
  gui,
  project,
}) => {
  const part = "SAP_PY";
  const file = join(project.dir, "parts/power", `${part}.toml`);
  const joint = () =>
    (JSON.parse(project.cli("--json", "part", "show", part)) as PartView).part.joint;
  // デモの展開式パドルは太陽追尾の関節を持つ。足す操作から始めるので、先に画面から外す
  // （外の CLI で外すと、開いたままの画面が古い revision を持ち、確定前の検査が競合で弾かれる）
  expect(joint()?.law).toBe("sun_tracking");

  await gui.open(gui.sidebar.getByTestId("nav-components"));
  await gui.main.locator('a[href$="?view=table"]').click();
  await gui.main
    .getByRole("row")
    .filter({ has: page.getByRole("cell", { name: part, exact: true }) })
    .click();
  const detail = page.getByRole("dialog");
  const section = detail.getByRole("region", { name: "Joint" });
  const form = page.getByRole("dialog").filter({ has: page.locator("form") });
  const confirm = form.locator('button[type="submit"]');
  await expect(section).toContainText("Sun tracking");
  await section.getByRole("button", { name: "Remove" }).click();
  await expect(confirm).toBeEnabled({ timeout: 60_000 });
  await confirm.click();
  await expect(form).toHaveCount(0);
  await expect(section).toContainText("No joint");
  expect(joint()).toBeUndefined();
  const before = await projectFiles(project.dir);

  // 追加: 追尾する関節（デバッグビルドの検査は混むと遅いので、確定できるまで長めに待つ）
  await section.getByRole("button", { name: "Add joint" }).click();
  await expect(confirm).toBeDisabled();
  await form.locator("#joint-axis").fill("0 1 0");
  await form.locator("#joint-track").fill("1 0 0");
  await form.locator("#joint-range").fill("-170 .. 170 deg");
  await expect(confirm).toBeEnabled({ timeout: 60_000 });
  await confirm.click();
  await expect(form).toHaveCount(0);
  await expect(section).toContainText("Sun tracking");
  await expect(section).toContainText("-170 .. 170 deg");
  expect(joint()).toEqual({
    law: "sun_tracking",
    axis: "0 1 0",
    track: "1 0 0",
    range: "-170 .. 170 deg",
  });
  expect(await readFile(file, "utf8")).toContain("[joint]");

  // 編集: 範囲だけを変える（欄を直すまで確定できない）
  await section.getByRole("button", { name: "Edit" }).click();
  await expect(confirm).toBeDisabled();
  await form.locator("#joint-range").fill("-90 .. 90 deg");
  await expect(confirm).toBeEnabled({ timeout: 60_000 });
  await confirm.click();
  await expect(form).toHaveCount(0);
  await expect(section).toContainText("-90 .. 90 deg");
  expect(joint()?.range).toBe("-90 .. 90 deg");

  // 外す: ファイルは元のバイトに戻る
  await section.getByRole("button", { name: "Remove" }).click();
  await expect(confirm).toBeEnabled({ timeout: 60_000 });
  await confirm.click();
  await expect(form).toHaveCount(0);
  await expect(section).toContainText("No joint");
  expect(joint()).toBeUndefined();
  expect(await projectFiles(project.dir)).toEqual(before);
});
