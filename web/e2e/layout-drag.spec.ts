import { expect, type Locator, type Page } from "@playwright/test";
import type { PartView } from "../src/api/gen/PartView";
import { test } from "./fixtures";
import { drag, type Point, pointIn, settled } from "./mouse";
import { projectFiles } from "./project";

test.use({ viewport: { width: 1600, height: 1000 }, locale: "en-US" });

/** 3D の画面の絵。`area` は中心と 1 辺（無ければ全体） */
async function picture(page: Page, canvas: Locator, area?: Point & { size: number }) {
  if (!area) return (await canvas.screenshot()).toString("base64");
  const { x, y, size } = area;
  const clip = { x: x - size / 2, y: y - size / 2, width: size, height: size };
  return (await page.screenshot({ clip })).toString("base64");
}

test("3D layout: dragging turns and slides the view, and the wheel zooms it", async ({
  page,
  gui,
}) => {
  await gui.open(gui.sidebar.getByTestId("nav-layout"));
  const canvas = gui.main.locator("canvas");
  await expect(canvas).toBeVisible();
  const box = await canvas.boundingBox();
  if (!box) throw new Error("Expected the canvas to have a size");
  // ビューキューブ（右下の角から 64 px）の面の中だけを見る。向きを変えたときだけ絵が変わる
  const cube = { x: box.x + box.width - 64, y: box.y + box.height - 64, size: 36 };
  const look = async () => ({
    scene: await picture(page, canvas),
    cube: await picture(page, canvas, cube),
  });
  const home = async () => {
    await gui.main.getByRole("button", { name: "Home view" }).click();
    await page.mouse.move(box.x + box.width / 2, box.y + 5);
    return settled(look);
  };
  // 部品の無い左上の角から始める（部品を選ばない）
  const from = { x: box.x + 30, y: box.y + 60 };
  const start = await home();

  const operations: { name: string; turns: boolean; run: () => Promise<void> }[] = [
    { name: "left drag", turns: true, run: () => drag(page, from, { x: 160, y: 60 }) },
    {
      name: "right drag",
      turns: false,
      run: () => drag(page, from, { x: 160, y: 60 }, { button: "right" }),
    },
    {
      name: "Shift + left drag",
      turns: false,
      run: async () => {
        await page.keyboard.down("Shift");
        await drag(page, from, { x: 160, y: 60 });
        await page.keyboard.up("Shift");
      },
    },
    {
      name: "wheel",
      turns: false,
      run: async () => {
        await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
        await page.mouse.wheel(0, -100);
      },
    },
  ];
  for (const { name, turns, run } of operations) {
    await test.step(name, async () => {
      await run();
      await expect.poll(async () => (await look()).scene === start.scene, name).toBe(false);
      const now = await settled(look);
      expect(now.cube !== start.cube, `${name}: the direction of the view`).toBe(turns);
      expect((await home()).cube === start.cube, `${name}: home`).toBe(true);
    });
  }
});

test("3D layout: a part is moved and turned by dragging its handle, and a click saves nothing", async ({
  page,
  gui,
  project,
}) => {
  const part = "STT";
  const body = () => {
    const pose = (JSON.parse(project.cli("--json", "part", "show", part)) as PartView).part.body;
    if (!pose) throw new Error(`${part} has no pose`);
    return { position: pose.position, orientation: pose.orientation };
  };
  const before = await projectFiles(project.dir);
  const start = body();
  await gui.open(gui.sidebar.getByTestId("nav-layout"));
  const canvas = gui.main.locator("canvas");
  await expect(canvas).toBeVisible();
  // ツリーで選ぶと、視点が部品の中心へ寄り、つまみの中心が画面の中ほどに来る
  await gui.main
    .getByRole("complementary", { name: "Parts tree" })
    .getByText(part, { exact: true })
    .click();
  await expect(gui.main.getByText(`Placement of ${part}`)).toBeVisible();
  await settled(() => picture(page, canvas));
  const handle = await pointIn(canvas);

  // 押して離しただけでは書かない
  await page.mouse.move(handle.x, handle.y);
  await page.mouse.down();
  await page.mouse.up();
  await settled(() => picture(page, canvas));
  expect(await projectFiles(project.dir)).toEqual(before);
  // つまみにマウスを重ねると色が変わるので、絵を比べるときは 3D の外へ外す
  const scene = async () => {
    await page.mouse.move(handle.x, 5);
    return picture(page, canvas);
  };
  const aimed = await scene();

  // 保存のあとの読み直しを、元に戻すまで届かせない（動かした位置を一度も読まずに元の位置を読む。#1010）
  let reload = () => {};
  const undone = new Promise<void>((resolve) => {
    reload = resolve;
  });
  await page.route(/\/(design|parts)$/, async (route) => {
    await undone;
    await route.continue();
  });
  await drag(page, handle, { x: 60, y: 30 });
  await expect.poll(body).not.toEqual(start);
  const moved = body();
  expect(moved.position).not.toEqual(start.position);
  expect(moved.orientation).toEqual(start.orientation);

  await page.keyboard.press("Control+z");
  await expect.poll(() => projectFiles(project.dir)).toEqual(before);
  reload();
  // ファイルが戻ってから、読み直した設計で部品とつまみが元の場所に描かれるまで待つ
  await expect.poll(async () => (await scene()) === aimed).toBe(true);

  // 回転: 中心のつまみを引くと、位置はそのままで向きだけが変わる
  await gui.main.getByRole("radio", { name: "Rotate", exact: true }).click();
  await settled(scene);
  await drag(page, handle, { x: 90, y: 40 });
  await expect.poll(body).not.toEqual(start);
  const turned = body();
  expect(turned.position).toEqual(start.position);
  expect(turned.orientation).not.toEqual(start.orientation);

  await page.keyboard.press("Control+z");
  await expect.poll(() => projectFiles(project.dir)).toEqual(before);
});
