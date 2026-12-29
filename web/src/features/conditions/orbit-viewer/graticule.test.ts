import { describe, expect, it } from "vitest";
import { coastSegments, graticuleLines } from "./graticule";
import type { Vec3 } from "./view-model";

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

describe("球面の海岸線", () => {
  it("折れ線を線分の組にする（折れ線どうしはつながない）", () => {
    const a: Vec3 = [1, 0, 0];
    const b: Vec3 = [0, 1, 0];
    const c: Vec3 = [0, 0, 1];
    const d: Vec3 = [-1, 0, 0];
    const e: Vec3 = [0, -1, 0];
    expect(coastSegments([[a, b, c], [d, e], [a]])).toEqual([a, b, b, c, d, e]);
  });
});
