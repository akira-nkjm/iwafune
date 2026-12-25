import { expect, it } from "vitest";
import type { Box } from "../layout/geometry";
import { endNamesBox, labelBox, overlaps, placeLabels } from "../layout/labels";
import { LineStore } from "./line-store";

it("ほかの線の経路と端の名前の箱を、いま描いている場所で返す", () => {
  const store = new LineStore();
  // 右側の端子から、手で直した経路が下へ出ている線（名前は端子の側に合わせて、線の上に並ぶ）
  const line = (y: number) => ({
    key: String(y),
    points: [
      { x: 0, y },
      { x: 0, y: y + 80 },
    ],
    nets: ["N"],
    names: [endNamesBox({ x: 0, y }, "right", ["P1", "P2"])],
  });
  store.set("a", line(100));
  store.set("b", line(200));
  store.set("a", line(300));
  expect(store.routes().get("a")?.[0]).toEqual({ x: 0, y: 300 });
  expect(store.otherNames("b")).toEqual(line(300).names);
  expect(store.otherNames("a")).toEqual(line(200).names);
  store.set("a", null);
  expect(store.otherNames("b")).toEqual([]);
  expect([...store.routes().keys()]).toEqual(["b"]);
});

it("置き直すラベルは、ほかの線のラベルを避ける", () => {
  // 上下に並ぶ 2 本の水平な線。下の線のラベル（y=66）の場所をカードが塞ぐと、次の候補（y=30）は上の線のラベルに重なる
  const route = (y: number) => [
    { x: 0, y },
    { x: 200, y },
  ];
  const routes = new Map([
    ["upper", route(0)],
    ["lower", route(48)],
  ]);
  const card = { x: 0, y: 60, width: 200, height: 20 };
  const upper = labelBox({ x: 100, y: 18 }, "×2");
  const store = new LineStore();
  store.setLabel("upper", { box: upper, auto: true });
  const place = (boxes: ReturnType<LineStore["otherLabels"]>) =>
    placeLabels(routes, new Map([["lower", "×2"]]), [card, ...boxes]).get("lower");
  const before = place([]);
  const after = place(store.otherLabels("lower"));
  expect(before && overlaps(labelBox(before, "×2"), upper)).toBe(true);
  expect(after && overlaps(labelBox(after, "×2"), upper)).toBe(false);
});

it("置き直したラベルどうしは、ID が後の線だけが避ける", () => {
  const store = new LineStore();
  const [a, b, c] = [0, 50, 100].map((y) => labelBox({ x: 0, y }, "×2")) as [Box, Box, Box];
  store.setLabel("a", { box: a, auto: false });
  store.setLabel("b", { box: b, auto: false });
  store.setLabel("c", { box: c, auto: true });
  expect(store.otherLabels("a")).toEqual([c]);
  expect(store.otherLabels("b")).toEqual([a, c]);
  expect(store.otherLabels("c")).toEqual([a, b]);
  store.setLabel("a", null);
  expect(store.otherLabels("b")).toEqual([c]);
});

it("ラベルの場所が変わったときだけ、ほかの線に知らせる", async () => {
  const store = new LineStore();
  const label = (y: number) => ({ box: labelBox({ x: 0, y }, "×2"), auto: true });
  store.setLabel("a", label(0));
  await Promise.resolve();
  const first = store.snapshot();
  store.setLabel("a", label(0));
  await Promise.resolve();
  expect(store.snapshot()).toBe(first);
  store.setLabel("a", label(10));
  await Promise.resolve();
  expect(store.snapshot()).toBe(first + 1);
});
