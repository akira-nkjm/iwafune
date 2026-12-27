import { expect, it } from "vitest";
import { portId } from "../model";
import { bundledDots, namedEnds } from "./port-dots";

const id = "card:A";
const names = ["P1", "P2", "P3"];

it("名前が 2 つ以上並ぶ線の端だけを、カードごとに集める", () => {
  const edge = { id: "e", source: id, sourceHandle: portId(id, "P1"), target: "card:B" };
  const ends = namedEnds([
    { ...edge, targetHandle: "h", data: { sourceLabel: "P1\nP2\nP3", targetLabel: "Q1" } },
  ]);
  expect([...ends]).toEqual([[id, [{ handle: portId(id, "P1"), names }]]]);
});

it("点を描かないポートの点を、線の端の名前と同じ行の高さに 1 つずつ置く", () => {
  const card = { id, bundled: ["P2", "P3", "GONE"] };
  const end = { handle: portId(id, "P1"), names };
  const at = { left: { x: 0, y: 40 }, right: { x: 150, y: 40 }, top: { x: 80, y: 0 } };
  for (const side of ["left", "right", "top"] as const) {
    const handles = new Map([[end.handle, { ...at[side], side }]]);
    const dots = bundledDots(card, [end], handles);
    // 名前の無いポート（GONE）の点は出さない
    expect(dots.map((d) => d.port)).toEqual(["P2", "P3"]);
    const [p2, p3] = dots;
    if (!p2 || !p3) throw new Error("no dot");
    // 名前は線の上に、上から P1・P2・P3 の順に並ぶ
    expect(p2.y).toBeLessThan(p3.y);
    expect(p3.y).toBeLessThan(at[side].y);
    if (side !== "top") expect(p2.x > 0 && p2.x < 150).toBe(true);
  }
  expect(bundledDots(card, [end], new Map())).toEqual([]);
});
