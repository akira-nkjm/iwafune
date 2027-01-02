import { describe, expect, it } from "vitest";
import type { JointMotionView, PartRow } from "@/api/types";
import { fixture } from "@/test/fixture";
import { activeAngles, angleRange, angleText, posedBoxes } from "./joint-pose";
import type { Box3D } from "./scene";

const base = fixture.parts[0]!;
const QUARTER = Math.PI / 2;
const H = Math.SQRT1_2;

const part = (id: string, moved_by: string[], joint_motion?: JointMotionView): PartRow => ({
  ...base,
  id,
  moved_by,
  joint_motion,
});
const box = (id: string, position: Box3D["position"]): Box3D => ({
  id,
  position,
  orientation: [1, 0, 0, 0],
  size: [1, 1, 1],
  shape: "box",
  axis: "z",
  color: "#000000",
  sized: true,
  structure: false,
});

/** BODY に ARM（支点 (1, 0, 0)、Z 軸）、ARM の先に TIP（支点 (3, 0, 0)、X 軸）、TIP の先に CELL */
const parts = [
  part("BODY", []),
  part("ARM", ["ARM"], { pivot: [1, 0, 0], axis: [0, 0, 1] }),
  part("TIP", ["TIP", "ARM"], { pivot: [3, 0, 0], axis: [1, 0, 0], range: [-1, 1] }),
  part("CELL", ["TIP", "ARM"]),
];
const boxes = [
  box("BODY", [0, 0, 0]),
  box("ARM", [2, 0, 0]),
  box("TIP", [3, 0, 0]),
  box("CELL", [3, 1, 0]),
];

const at = (angles: [string, number][]) =>
  new Map(posedBoxes(boxes, parts, new Map(angles)).map((b) => [b.id, b]));
const near = (actual: readonly number[] | undefined, expected: number[]) =>
  expected.forEach((v, i) => {
    expect(actual?.[i]).toBeCloseTo(v, 12);
  });

describe("関節の角度で箱を回す", () => {
  it("角度がすべて 0 なら箱をそのまま返す", () => {
    expect(posedBoxes(boxes, parts, new Map([["ARM", 0]]))).toBe(boxes);
  });

  it("関節を持つ部品と、その上の部品だけを支点のまわりに回す", () => {
    const b = at([["ARM", QUARTER]]);
    expect(b.get("BODY")).toBe(boxes[0]);
    // 支点 (1, 0, 0) から +X に 1 と 2 の点は、+Y に 1 と 2 へ。CELL は (2, 1, 0) → (−1, 2, 0)
    near(b.get("ARM")?.position, [1, 1, 0]);
    near(b.get("TIP")?.position, [1, 2, 0]);
    near(b.get("CELL")?.position, [0, 2, 0]);
    near(b.get("CELL")?.orientation, [H, 0, 0, H]);
  });

  it("連鎖した関節は、近い関節のあとに親の関節を重ねる", () => {
    const b = at([
      ["ARM", QUARTER],
      ["TIP", QUARTER],
    ]);
    // CELL: X 軸まわりで (3, 0, 1)、そのあと Z 軸まわりで (1, 2, 1)。姿勢は Rz(90°)·Rx(90°)
    near(b.get("CELL")?.position, [1, 2, 1]);
    near(b.get("CELL")?.orientation, [0.5, 0.5, 0.5, 0.5]);
  });

  it("関節の無くなった部品と 0 の角度は数えない", () => {
    const angles = new Map([
      ["GONE", 1],
      ["ARM", 0],
      ["TIP", 0.5],
      ["BODY", 1],
    ]);
    expect(activeAngles(parts, angles)).toEqual([["TIP", 0.5]]);
  });

  it("範囲が無ければ 1 周、角度は度で見せる", () => {
    expect(angleRange(parts[1]!.joint_motion!)).toEqual([-Math.PI, Math.PI]);
    expect(angleRange(parts[2]!.joint_motion!)).toEqual([-1, 1]);
    expect([0, -0, QUARTER, (22.54 * Math.PI) / 180].map(angleText)).toEqual([
      "0°",
      "0°",
      "90°",
      "22.5°",
    ]);
  });
});
