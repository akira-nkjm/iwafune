import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { boxGlb } from "../src/test/glb";
import { boxStep } from "../src/test/step";
import { still } from "./canvas";
import { test } from "./fixtures";

test("a part's shape file is drawn, and a file that cannot be drawn is named", async ({
  gui,
  project,
  page,
}) => {
  await mkdir(join(project.dir, "shapes"), { recursive: true });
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

test("a STEP file chosen in the layout is converted, saved and drawn", async ({
  gui,
  page,
  project,
}) => {
  await gui.open(gui.sidebar.getByTestId("nav-layout"));
  await gui.main.getByRole("treeitem", { name: "OBC", exact: true }).click();
  const choose = (size: readonly [number, number, number], name = "my box.step") =>
    gui.main
      .getByLabel("Choose a STEP or GLB file…")
      .and(gui.main.locator("input"))
      .setInputFiles({
        name,
        mimeType: "application/step",
        buffer: Buffer.from(boxStep(size)),
      });
  await choose([300, 200, 100]);
  await expect(gui.main.getByText("shapes/my_box.glb", { exact: true })).toBeVisible();
  const notices = gui.main.getByRole("list", { name: "Shape file notices" });
  await expect(notices).toContainText("OBC: my_box.glb is 300 mm × 200 mm × 100 mm");
  expect(project.cli("geometry", "shape", "my_box.glb")).toContain("is a GLB file");

  // 同じ名前の違うファイルは、確かめてから置き換え、描き直す
  await choose([400, 200, 100]);
  await expect(gui.main.getByText("already exists with different contents")).toBeVisible();
  await expect(notices).toContainText("300 mm × 200 mm × 100 mm");
  await gui.main.getByRole("button", { name: "Replace", exact: true }).click();
  await expect(notices).toContainText("OBC: my_box.glb is 400 mm × 200 mm × 100 mm");

  // 保存の返事が来る前に別の部品を選んでも、確認は通知で出て、そこから置き換えられる
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route("**/shapes/my_box.glb", async (route) => {
    if (route.request().method() === "POST") await held;
    await route.continue();
  });
  const saving = page.waitForRequest(
    (r) => r.method() === "POST" && r.url().endsWith("/shapes/my_box.glb"),
  );
  await choose([500, 200, 100]);
  await saving;
  await gui.main.getByRole("treeitem", { name: "STT", exact: true }).click();
  await expect(gui.main.getByText("Placement of STT")).toBeVisible();
  // 取り込みの最中は、部品を選び直しても次のファイルを選べない
  await gui.main.getByRole("treeitem", { name: "OBC", exact: true }).click();
  const chooser = gui.main.getByRole("button", { name: "Choose a STEP or GLB file…" });
  await expect(chooser).toBeDisabled();
  await gui.main.getByRole("treeitem", { name: "STT", exact: true }).click();
  await expect(chooser).toBeEnabled();
  release();
  const asked = page
    .getByRole("listitem")
    .filter({ hasText: "already exists with different contents" });
  await expect(asked).toContainText("Shape file of OBC");
  // 答える前に別のファイルを取り込んでいても、置き換えたファイルを部品が使う
  await gui.main.getByRole("treeitem", { name: "OBC", exact: true }).click();
  await choose([300, 200, 100], "other.step");
  await expect(gui.main.getByText("shapes/other.glb", { exact: true })).toBeVisible();
  await asked.getByRole("button", { name: "Replace", exact: true }).click();
  await expect(gui.main.getByText("shapes/my_box.glb", { exact: true })).toBeVisible();
  await expect(notices).toContainText("OBC: my_box.glb is 500 mm × 200 mm × 100 mm");
  await gui.settled();
});

test("a shape file that fits the size replaces the box, and the view takes it in", async ({
  gui,
  project,
  page,
}) => {
  await mkdir(join(project.dir, "shapes"), { recursive: true });
  // 外接箱は STT の size と同じで、見た目は箱と違う形（向かい合う角の小さな箱 2 つ）
  const corners = boxGlb([0.01, 0.01, 0.01], (json) => {
    json.scenes = [{ nodes: [0, 1] }];
    json.nodes = [
      { mesh: 0, translation: [0.025, 0.04, 0.025] },
      { mesh: 0, translation: [-0.025, -0.04, -0.025] },
    ];
  });
  await writeFile(join(project.dir, "shapes", "corners.glb"), corners);
  project.cli("set", "STT.shape_file", "corners.glb");
  // 初めの視点（箱だけが入る）からは外れる所に置く
  project.cli("set", "STT.shape_file_offset", "1 0 0 m");
  await gui.settled();
  await page.reload();
  // 形状は、箱だけの初めの視点が決まってから届くようにする
  let deliver = () => {};
  const held = new Promise<void>((resolve) => {
    deliver = resolve;
  });
  await page.route("**/api/v1/shapes/corners.glb", async (route) => {
    await held;
    await route.continue();
  });
  // `gui.open` は通信が終わるまで待つので、ここでは使わない
  await gui.sidebar.getByTestId("nav-layout").click();
  const canvas = gui.main.locator("canvas");
  await expect(canvas).toBeVisible();
  const boxes = await still(page);
  deliver();
  await expect.poll(async () => (await canvas.screenshot()).equals(boxes)).toBe(false);
  const shaped = await still(page);
  // 設計はテストの間で共有するので、ほかの部品の知らせは出ていてよい
  const notices = gui.main.getByRole("list", { name: "Shape file notices" });
  await expect(notices.getByText("corners.glb")).toHaveCount(0);

  // ホームは全体を収める。押しても絵が変わらなければ、もう全体へ合わせ直している
  const home = async () => {
    await gui.main.getByRole("button", { name: "Home view (reset the camera)" }).click();
    await page.mouse.move(0, 0);
    return still(page);
  };
  const fitted = async () => {
    await page.mouse.move(0, 0);
    const now = await still(page);
    expect((await home()).equals(now)).toBe(true);
    return now;
  };
  expect((await fitted()).equals(shaped)).toBe(true);

  // 視点を動かしていなければ、表示を切ったときも入れ直したときも合わせ直す
  const toggle = gui.main.getByRole("button", { name: "Shape files" });
  await toggle.click();
  const unshaped = await fitted();
  expect(unshaped.equals(shaped)).toBe(false);
  await toggle.click();
  expect((await fitted()).equals(shaped)).toBe(true);

  // 同じ所に同じ大きさの箱を置いた絵とは違う（外接箱ではなく、ファイルの形を描いている）
  const envelope = boxGlb([0.06, 0.09, 0.06]);
  await writeFile(join(project.dir, "shapes", "envelope.glb"), envelope);
  project.cli("set", "STT.shape_file", "envelope.glb");
  const loaded = page.waitForResponse((r) => r.url().endsWith("/api/v1/shapes/envelope.glb"));
  await page.reload();
  await loaded;
  await expect(canvas).toBeVisible();
  // 視点をそろえてから比べる（違いが形だけになるように）
  let enveloped = await home();
  await expect
    .poll(async () => {
      enveloped = await home();
      return enveloped.equals(unshaped);
    })
    .toBe(false);
  await expect(notices.getByText("envelope.glb")).toHaveCount(0);
  expect(enveloped.equals(shaped)).toBe(false);
});
