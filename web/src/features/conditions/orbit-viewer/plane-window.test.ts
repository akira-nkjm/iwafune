import { describe, expect, it } from "vitest";
import {
  boundsKey,
  fitView,
  inWindow,
  metresPerPixel,
  PLANE_ZOOM,
  panned,
  windowOf,
  zoomedAbout,
} from "./plane-window";

const bounds = { cx: 10, cy: -20, hx: 100, hy: 50 };
const fit = fitView(bounds);

describe("平面の図の窓", () => {
  it("区画の縦横比で広げ、範囲の全体を収める。x と y の縮尺は等しい", () => {
    // 横長の区画（400 × 100）では縦で決まる: 100 m を 100 px に、横は 400 m ぶん見える
    expect(windowOf(fit, bounds, { width: 400, height: 100 })).toEqual({
      cx: 10,
      cy: -20,
      hx: 200,
      hy: 50,
    });
    // 縦長の区画では横で決まる
    expect(windowOf(fit, bounds, { width: 100, height: 400 })).toEqual({
      cx: 10,
      cy: -20,
      hx: 100,
      hy: 400,
    });
    expect(metresPerPixel(bounds, { width: 400, height: 100 }, 2)).toBe(0.5);
  });

  it("移動は中心だけを動かす", () => {
    expect(panned(fit, 5, -3)).toEqual({ cx: 15, cy: -23, zoom: 1 });
  });

  it("拡大しても、指した点は窓の中の同じ割合の所に残る", () => {
    // (60, 30) は中心から (+50, +50)。2 倍に拡大すると、中心からの隔たりは半分の (+25, +25) になる
    expect(zoomedAbout(fit, [60, 30], 2)).toEqual({ cx: 35, cy: 5, zoom: 2 });
    // 中心を指せば中心は動かない
    expect(zoomedAbout(fit, [10, -20], 0.5)).toEqual({ cx: 10, cy: -20, zoom: 0.5 });
  });

  it("拡大率は、合わせた窓に対して範囲に収める", () => {
    expect(zoomedAbout(fit, [10, -20], 1e9).zoom).toBe(PLANE_ZOOM.max);
    expect(zoomedAbout(fit, [10, -20], 1e-9).zoom).toBe(PLANE_ZOOM.min);
    // 上限にいるときにさらに拡大しても、窓は動かない
    const most = zoomedAbout(fit, [60, 30], 1e9);
    expect(zoomedAbout(most, [60, 30], 2)).toEqual(most);
  });

  it("窓の中かどうかは境を含み、縦と横を別に見る。値の同じ範囲は同じ印になる", () => {
    const w = windowOf(fit, bounds, { width: 200, height: 100 });
    expect(inWindow(w, [110, 30])).toBe(true);
    expect(inWindow(w, [110.1, 30])).toBe(false);
    expect(inWindow(w, [110, 30.1])).toBe(false);
    expect(boundsKey(bounds)).toBe(boundsKey({ ...bounds }));
    expect(boundsKey(bounds)).not.toBe(boundsKey({ ...bounds, hy: 51 }));
  });
});
