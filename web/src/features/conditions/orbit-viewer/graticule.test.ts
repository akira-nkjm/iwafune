import { describe, expect, it } from "vitest";
import { coastSegments, graticuleLines } from "./graticule";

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
  it("折れ線を、半径 1 の球面の上の線分の組にする（経度 0°・緯度 0° が +x、東経 90° が +y、北が +z）", () => {
    const pts = coastSegments([
      [
        [0, 0],
        [90, 0],
        [90, 90],
      ],
      [
        [180, 0],
        [170, 0],
      ],
    ]);
    // 線分は 2 + 1 本で、点はその倍
    expect(pts).toHaveLength(6);
    const want = [
      [1, 0, 0],
      [0, 1, 0],
      [0, 1, 0],
      [0, 0, 1],
      [-1, 0, 0],
    ];
    want.forEach((w, i) => {
      w.forEach((v, k) => {
        expect(pts[i]?.[k]).toBeCloseTo(v, 12);
      });
    });
  });
});
