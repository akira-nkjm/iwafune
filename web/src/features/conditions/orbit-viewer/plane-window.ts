/**
 * 平面の図に見せる範囲（窓）の計算（DOM を使わない純粋な関数）。x と y は同じ縮尺で、窓の縦横比は描く区画に合わせる。
 * 利用者が動かした分は、中心と「合わせた窓に対する拡大率」（`PlaneView`）で持つので、区画の大きさが変わっても保たれる。
 */
import { clampZoom } from "@/lib/wheel-input";
import type { Bounds, Pt, Window } from "./rotating-model";

/** 合わせた窓に対する、最も拡大したときと最も縮小したときの拡大率 */
export const PLANE_ZOOM = { max: 1e4, min: 0.02 } as const;

/** 描く区画の大きさ [px] */
export interface PlotSize {
  width: number;
  height: number;
}

/** 見ている所: 中心（図の座標 [m]）と、合わせた窓に対する拡大率 */
export interface PlaneView {
  cx: number;
  cy: number;
  zoom: number;
}

/** 縮尺を決めるのに使う、範囲の半幅 */
type HalfSize = Pick<Bounds, "hx" | "hy">;

/** `bounds` をちょうど収める見方 */
export function fitView(bounds: Bounds): PlaneView {
  return { cx: bounds.cx, cy: bounds.cy, zoom: 1 };
}

/** 画面の 1 px の、図の座標での長さ [m]。`bounds` の縦と横の両方が区画に収まる縮尺を `zoom` 倍する */
export function metresPerPixel(bounds: HalfSize, size: PlotSize, zoom: number): number {
  return (2 * Math.max(bounds.hx / size.width, bounds.hy / size.height)) / zoom;
}

/** 区画に見せる窓 */
export function windowOf(view: PlaneView, bounds: HalfSize, size: PlotSize): Window {
  const k = metresPerPixel(bounds, size, view.zoom);
  return { cx: view.cx, cy: view.cy, hx: (k * size.width) / 2, hy: (k * size.height) / 2 };
}

/** 見ている所を図の座標で (`dx`, `dy`) [m] だけ動かす */
export function panned(v: PlaneView, dx: number, dy: number): PlaneView {
  return { ...v, cx: v.cx + dx, cy: v.cy + dy };
}

/** 点 `at`（図の座標）を画面の同じ所に留めたまま `factor` 倍に拡大する（>1 で拡大）。拡大率は `PLANE_ZOOM` に収める */
export function zoomedAbout(v: PlaneView, at: Pt, factor: number): PlaneView {
  const zoom = clampZoom(v.zoom * factor, PLANE_ZOOM.min, PLANE_ZOOM.max);
  const k = v.zoom / zoom;
  return { cx: at[0] + (v.cx - at[0]) * k, cy: at[1] + (v.cy - at[1]) * k, zoom };
}

/** 点が窓の中か（境を含む） */
export function inWindow(w: Window, p: Pt): boolean {
  return Math.abs(p[0] - w.cx) <= w.hx && Math.abs(p[1] - w.cy) <= w.hy;
}

/** 範囲の値の印（同じ値の範囲は同じ文字列。描くたびに作り直される範囲を、参照でなく値で比べる） */
export function boundsKey(b: Bounds): string {
  return `${b.cx},${b.cy},${b.hx},${b.hy}`;
}
