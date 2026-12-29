import { describe, expect, it } from "vitest";
import { inWindow, PLANE_ZOOM, panned, windowKey, zoomedAbout } from "./plane-window";

const fit = { cx: 10, cy: -20, half: 100 };

describe("平面の図の窓の移動と拡大", () => {
  it("移動は中心だけを動かす", () => {
    expect(panned(fit, 5, -3)).toEqual({ cx: 15, cy: -23, half: 100 });
  });

  it("拡大しても、指した点は窓の中の同じ割合の所に残る", () => {
    // (60, 30) は中心から (+0.5, +0.5) × 半幅。2 倍に拡大すると半幅 50 で、中心は (60 − 25, 30 − 25)
    expect(zoomedAbout(fit, fit, [60, 30], 2)).toEqual({ cx: 35, cy: 5, half: 50 });
    // 中心を指せば中心は動かない
    expect(zoomedAbout(fit, fit, [10, -20], 0.5)).toEqual({ cx: 10, cy: -20, half: 200 });
  });

  it("拡大率は、合わせた窓に対して範囲に収める", () => {
    expect(zoomedAbout(fit, fit, [10, -20], 1e9).half).toBeCloseTo(100 / PLANE_ZOOM.max, 9);
    expect(zoomedAbout(fit, fit, [10, -20], 1e-9).half).toBeCloseTo(100 / PLANE_ZOOM.min, 6);
    // 上限にいるときにさらに拡大しても、窓は動かない
    const most = zoomedAbout(fit, fit, [60, 30], 1e9);
    const again = zoomedAbout(most, fit, [60, 30], 2);
    expect(again.cx).toBeCloseTo(most.cx, 9);
    expect(again.half).toBeCloseTo(most.half, 12);
  });

  it("窓の中かどうかは境を含む。値の同じ窓は同じ印になる", () => {
    expect(inWindow(fit, [110, 80])).toBe(true);
    expect(inWindow(fit, [110.1, 80])).toBe(false);
    expect(windowKey(fit)).toBe(windowKey({ ...fit }));
    expect(windowKey(fit)).not.toBe(windowKey(panned(fit, 1, 0)));
  });
});
