import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { boxGlb } from "../src/test/glb";
import { test } from "./fixtures";

test("a part's shape file is drawn, and a file that cannot be drawn is named", async ({
  gui,
  project,
  page,
}) => {
  await mkdir(join(project.dir, "shapes"));
  // STT の外形と違う大きさにして、食い違いの知らせが出ることで、読めて寸法を測れたことを確かめる
  await writeFile(join(project.dir, "shapes", "stt.glb"), boxGlb([0.3, 0.2, 0.1]));
  project.cli("set", "STT.shape_file", "stt.glb");
  const empty = boxGlb([1, 1, 1], (json) => {
    json.nodes = [{}];
  });
  await writeFile(join(project.dir, "shapes", "empty.glb"), empty);
  project.cli("set", "BAT.shape_file", "empty.glb");
  await gui.settled();
  await page.reload();
  const loaded = page.waitForResponse((r) => r.url().endsWith("/api/v1/shapes/stt.glb"));
  await gui.open(gui.sidebar.getByTestId("nav-layout"));
  expect((await loaded).headers()["content-type"]).toBe("model/gltf-binary");
  await expect(gui.main.locator("canvas")).toBeVisible();
  const notices = gui.main.getByRole("list", { name: "Shape file notices" });
  await expect(notices.getByRole("listitem")).toHaveCount(2);
  await expect(notices).toContainText("STT: stt.glb is 300 mm × 100 mm × 200 mm, but size is");
  await expect(notices).toContainText("shapes/empty.glb");
  const toggle = gui.main.getByRole("button", { name: "Shape files" });
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
});
