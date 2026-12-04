import { expect } from "@playwright/test";
import { test } from "./fixtures";
import { projectFiles } from "./project";

test("the launch configuration is cleared and set again from the settings page", async ({
  gui,
  project,
}) => {
  const key = "conditions.launch.configuration";
  // 編集のあとは解析が読み直されるので、デバッグビルドでは画面が追いつくまで待つ
  const slow = { timeout: 90_000 };
  const before = await projectFiles(project.dir);
  // デモの打ち上げ条件は形態 STOWED を選んでいる
  expect(project.cli("setting", "ls")).toMatch(new RegExp(`${key}\\s+STOWED`));

  await gui.open(gui.sidebar.getByTestId("nav-settings"));
  const select = gui.main.getByLabel(key);
  await expect(select).toHaveValue("STOWED");

  await select.selectOption("");
  await expect(select).toHaveValue("", slow);
  await expect.poll(() => project.cli("setting", "ls")).not.toMatch(new RegExp(`${key}\\s+STOWED`));

  await select.selectOption("STOWED");
  await expect(select).toHaveValue("STOWED", slow);
  await expect.poll(() => project.cli("setting", "ls")).toMatch(new RegExp(`${key}\\s+STOWED`));

  // 消してから選び直した結果は、はじめのファイルとバイト単位で同じ（CLI の `fune set` と同じ Op）
  expect(await projectFiles(project.dir)).toEqual(before);
});
