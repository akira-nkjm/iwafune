import { expect } from "@playwright/test";
import { test } from "./fixtures";

test.use({ locale: "en-US" });

// 外の CLI で設計が進んだあと、読み直さずに開いたダイアログは、人の操作なしで確定前の検査をやり直して確定できる
test("a dialog opened after an external CLI edit rechecks by itself and confirms", async ({
  page,
  gui,
  project,
}) => {
  const conflicts: string[] = [];
  page.on("response", (r) => {
    if (r.status() === 409 && r.url().endsWith("/api/v1/ops")) conflicts.push(r.url());
  });

  await gui.open(gui.sidebar.getByTestId("nav-cases"));
  // 画面が設計を読んだあとに、外の CLI で設計を進める（GUI は読み直さない）
  project.cli("case", "set", "e2e_external", "--mode", "NOMINAL");

  await gui.main.getByTestId("add-case").click();
  const dialog = page.getByRole("dialog").filter({ has: page.locator("form") });
  await dialog.locator("#case-id").fill("e2e_case");
  const confirm = dialog.locator('button[type="submit"]');
  await expect(confirm).toBeEnabled({ timeout: 60_000 });
  // 古い revision で弾かれ、自動で読み直して通った（理由の赤い文は出ていない）
  expect(conflicts.length).toBeGreaterThan(0);
  await expect(dialog.locator(".text-neg-ink")).toHaveCount(0);

  await confirm.click();
  await expect(dialog).toHaveCount(0);
  expect(project.cli("case", "ls")).toContain("e2e_case");
  expect(project.cli("case", "ls")).toContain("e2e_external");
});
