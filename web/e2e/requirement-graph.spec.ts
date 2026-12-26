import { expect } from "@playwright/test";
import { test } from "./fixtures";
import { drag, pointIn, settled } from "./mouse";
import { projectFiles } from "./project";

test.use({ viewport: { width: 1600, height: 1000 }, locale: "en-US" });

test("requirement graph: dragging links a parent, refuses a cycle and moves the canvas", async ({
  page,
  gui,
  project,
}) => {
  const [parent, child] = ["R_MISSION", "R_POWER"];
  const before = await projectFiles(project.dir);
  const file = async (id: string) =>
    (await projectFiles(project.dir)).get(`requirements/${id}.toml`)?.toString() ?? "";
  await gui.open(gui.sidebar.locator('a[href="/design/requirements"]'));
  await gui.main.getByRole("link", { name: "Graph", exact: true }).click();
  const graph = gui.main.getByTestId("requirement-graph");
  const card = (id: string) => graph.locator(`.react-flow__node[data-id="requirement:${id}"]`);
  await expect(card(parent)).toBeVisible({ timeout: 90_000 });
  const viewport = graph.locator(".react-flow__viewport");
  const view = () => viewport.evaluate((el) => getComputedStyle(el).transform);

  // 何もない所のドラッグで図を動かす
  const start = await settled(view);
  await drag(page, await pointIn(graph, 0.005, 0.5), { x: 20, y: -30 });
  await expect.poll(view).not.toBe(start);
  await drag(page, await pointIn(graph, 0.03, 0.5), { x: -20, y: 30 });
  await expect.poll(view).toBe(start);

  // つなぐカードが 2 つとも入るように、図の全体を収める
  await graph.getByRole("button", { name: "Fit View" }).click();
  await settled(view);
  const connect = async (from: string, to: string) => {
    const a = await pointIn(card(from).locator(".react-flow__handle.source"));
    const b = await pointIn(card(to).locator(".react-flow__handle.target"));
    await drag(page, a, { x: b.x - a.x, y: b.y - a.y });
  };
  await connect(parent, child);
  await expect.poll(() => file(child)).toContain(`derives_from = ["${parent}"]`);

  await expect(
    graph.locator(`.react-flow__edge[data-id*="${parent}"][data-id*="${child}"]`),
  ).toBeAttached();

  // 子を親の上位にすると循環になるので、理由を出して書かない。つなぐと子は次の列へ移るので、動き終わるのを待つ
  const linked = await projectFiles(project.dir);
  await settled(() => card(child).boundingBox());
  await connect(child, parent);
  await expect(page.getByText(`${child} cannot be the parent of ${parent}`)).toBeVisible();
  expect(await projectFiles(project.dir)).toEqual(linked);

  await page.keyboard.press("Control+z");
  await expect.poll(() => projectFiles(project.dir)).toEqual(before);
});
