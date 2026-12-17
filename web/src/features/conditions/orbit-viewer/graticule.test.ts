import { describe, expect, it } from "vitest";
import { graticuleLines } from "./graticule";

describe("球面の格子線", () => {
  it("中心天体の半径に合わせて球面の上に載る（半径 1 でなくても離れない）", () => {
    for (const radius of [1, 0.2725, 109.2]) {
      for (const line of graticuleLines(radius))
        for (const [x, y, z] of line) expect(Math.hypot(x, y, z)).toBeCloseTo(radius, 9);
    }
  });

  it("同じ半径は同じ線を使い回す", () => {
    expect(graticuleLines(2)).toBe(graticuleLines(2));
  });
});
