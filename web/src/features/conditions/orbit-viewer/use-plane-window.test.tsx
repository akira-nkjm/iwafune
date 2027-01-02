import { useState } from "react";
import { renderToString } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Bounds, Window } from "./rotating-model";
import { usePlaneWindow } from "./use-plane-window";

/** `widths` の幅の区画で順に描き直して、そのつど受け取った窓を `seen` に足す（`bounds` と区画は、毎回新しいオブジェクト） */
function Probe({
  bounds,
  widths,
  seen,
}: {
  bounds: Bounds;
  widths: readonly number[];
  seen: Window[];
}) {
  const [n, setN] = useState(0);
  const box = { left: 76, top: 12, width: widths[n] ?? 0, height: 200 };
  seen.push(usePlaneWindow({ ...bounds }, box).window);
  if (n < widths.length - 1) setN(n + 1);
  return null;
}

function windowsOf(bounds: Bounds, widths: readonly number[]): Window[] {
  const seen: Window[] = [];
  renderToString(<Probe bounds={bounds} widths={widths} seen={seen} />);
  return seen;
}

describe("usePlaneWindow（平面の図の窓）", () => {
  const bounds = { cx: 1, cy: 2, hx: 30, hy: 10 };

  it("値が変わらない描き直し（時刻だけが進んだとき）では、同じ窓のオブジェクトを返す", () => {
    const [first, second] = windowsOf(bounds, [600, 600]);
    expect(first).toEqual({ cx: 1, cy: 2, hx: 30, hy: 10 });
    expect(second).toBe(first);
  });

  it("区画の大きさが変わったら、窓を計算し直す", () => {
    const [, second] = windowsOf(bounds, [600, 800]);
    expect(second).toEqual({ cx: 1, cy: 2, hx: 40, hy: 10 });
  });
});
