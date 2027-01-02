import { describe, expect, it } from "vitest";
import { nameOffset } from "./AxisGizmo";

describe("座標系の軸の名前の置き場所", () => {
  it("軸が画面の上で伸びる向きの外側に、点から離して置く", () => {
    const right = nameOffset(0.5, 0, 40, 16);
    expect(right.x).toBeGreaterThan(20);
    expect(right.y).toBe(0);
    const down = nameOffset(0, -1, 40, 16);
    expect(down.x).toBeCloseTo(0);
    expect(down.y).toBeLessThan(-8);
  });

  it("軸が視線と平行でも値が決まる", () => {
    expect(nameOffset(0, 0, 40, 16)).toEqual({ x: 0, y: 0 });
  });
});
