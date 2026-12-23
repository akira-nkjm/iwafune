import { expect, it } from "vitest";
import { endNamesBox } from "../layout/labels";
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
