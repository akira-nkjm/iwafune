import { expect, it } from "vitest";
import { bundledNames, endNamesBox } from "../layout/labels";
import { LineStore } from "./line-store";

it("描いている線の経路を返し、動かした線の端の名前は動かしたあとの場所で避ける", () => {
  const store = new LineStore();
  const line = (y: number) => ({
    key: String(y),
    points: [
      { x: 0, y },
      { x: 80, y },
    ],
    nets: ["N"],
  });
  store.set("a", line(100));
  store.set("b", line(200));
  store.set("a", line(300));
  store.set("b", null);
  expect([...store.routes().keys()]).toEqual(["a"]);
  expect(bundledNames([{ id: "a", sourceLabel: "P1,P2" }], store.routes())).toEqual([
    endNamesBox({ x: 0, y: 300 }, "right", ["P1", "P2"]),
  ]);
});
