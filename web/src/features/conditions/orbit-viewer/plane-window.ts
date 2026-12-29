/**
 * 平面の図の窓を、利用者が動かす・拡大するときの計算（DOM を使わない純粋な関数）。窓は図の座標 [m] の正方形で、
 * 初めは軌跡に合わせた窓（`planeWindow`）。
 */
import { clampZoom } from "@/lib/wheel-input";
import type { Pt, Window } from "./rotating-model";

/** 合わせた窓に対する、最も拡大したときと最も縮小したときの拡大率 */
export const PLANE_ZOOM = { max: 1e4, min: 0.02 } as const;

/** 窓を図の座標で (`dx`, `dy`) [m] だけ動かす */
export function panned(w: Window, dx: number, dy: number): Window {
  return { ...w, cx: w.cx + dx, cy: w.cy + dy };
}

/** 点 `at`（図の座標）を画面の同じ所に留めたまま `factor` 倍に拡大する（>1 で拡大）。`fit` に対する拡大率は `PLANE_ZOOM` に収める */
export function zoomedAbout(w: Window, fit: Window, at: Pt, factor: number): Window {
  const zoom = clampZoom((fit.half / w.half) * factor, PLANE_ZOOM.min, PLANE_ZOOM.max);
  const half = fit.half / zoom;
  const k = half / w.half;
  return { cx: at[0] + (w.cx - at[0]) * k, cy: at[1] + (w.cy - at[1]) * k, half };
}

/** 点が窓の中か（境を含む） */
export function inWindow(w: Window, p: Pt): boolean {
  return Math.abs(p[0] - w.cx) <= w.half && Math.abs(p[1] - w.cy) <= w.half;
}

/** 窓の値の印（同じ値の窓は同じ文字列。描くたびに作り直される窓を、参照でなく値で比べる） */
export function windowKey(w: Window): string {
  return `${w.cx},${w.cy},${w.half}`;
}
