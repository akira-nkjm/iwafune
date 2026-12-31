/**
 * 回転座標系の見方（2 天体が共に回る座標系）の描画用の変換（DOM・three.js を使わない純粋な関数）。
 * 座標変換はしない: 回転座標系の位置・時刻・蝕の区間・印・天体は API（`OrbitView::rotating_frames`）が返した値で、
 * ここは図に出す部分の切り出し・平面（x–y）への射影・図の窓と目盛りの決め方だけ。
 */
import type {
  OrbitView,
  OrbitViewFrame,
  OrbitViewPath,
  OrbitViewRotatingBody,
  OrbitViewRotatingFrame,
  OrbitViewRotatingPhase,
  OrbitViewRotatingRole,
} from "@/api/types";
import { inWindow } from "./plane-window";
import { type EarthView, missionTime, type Vec3, vecAt } from "./view-model";

/** 平面の点（回転座標系の x, y [m]） */
export type Pt = [number, number];

/** 座標系の選び方: 慣性系（API の見方 `space`）・地上軌跡・回転座標系（`index` は `OrbitView::rotating_frames` の添字）・日心（太陽が中心のフレーム） */
export type FrameChoice =
  | { kind: EarthView | "heliocentric" }
  | { kind: "rotating"; index: number };

/** 描き方（地上軌跡のほか）: x–y 平面への射影、または 3D */
export type PlaneDim = "plane" | "3d";

/** このフレーム（中心天体）で見せる回転座標系の添字（`view.rotating_frames` の中。原点が中心天体で、フレームの区間を含むもの） */
export function rotatingFramesOf(view: OrbitView, frame: OrbitViewFrame): number[] {
  return view.rotating_frames.flatMap((rf, i) =>
    rf.origin === frame.central && rf.phases.some((p) => frame.phases.includes(p.phase)) ? [i] : [],
  );
}

/** 回転座標系の中の区間（`OrbitView::phases` の添字で引く） */
export function rotatingPhase(
  rf: OrbitViewRotatingFrame,
  index: number,
): OrbitViewRotatingPhase | undefined {
  return rf.phases.find((p) => p.phase === index);
}

/**
 * 区間 `index` の軌道を、回転座標系の位置にした `OrbitViewPath`（時刻・周期の別は元の区間のまま。位置の列は同じ添字で時刻に対応）。
 * 区間が回転座標系に無いか、位置の列の長さが時刻と合わなければ null。
 */
export function rotatingPath(
  view: OrbitView,
  rf: OrbitViewRotatingFrame,
  index: number,
): OrbitViewPath | null {
  const path = view.phases[index]?.path;
  const rp = rotatingPhase(rf, index);
  if (!path || !rp || rp.position_m.length !== path.t_s.length) return null;
  return { ...path, position_m: rp.position_m, ecliptic_m: null };
}

/** 座標系の天体のうち、API が付けた役割が `role` のもの */
function byRole(rf: OrbitViewRotatingFrame, role: OrbitViewRotatingRole): OrbitViewRotatingBody[] {
  return rf.bodies.filter((b) => b.role === role);
}

/** 組のもう一方の天体（原点でないほう。主天体か副天体） */
export function partnerOf(rf: OrbitViewRotatingFrame): OrbitViewRotatingBody | undefined {
  return byRole(rf, "partner")[0];
}

/** 原点の天体 */
export function originOf(rf: OrbitViewRotatingFrame): OrbitViewRotatingBody | undefined {
  return byRole(rf, "origin")[0];
}

/** 原点のまわりを回る天体（軌跡を輪として描く） */
export function companionsOf(rf: OrbitViewRotatingFrame): OrbitViewRotatingBody[] {
  return byRole(rf, "companion").filter((b) => b.path !== null);
}

/** +x が組のもう一方から遠ざかる向きか（原点が副天体なら主天体が −x。原点が主天体なら +x が副天体へ向く） */
export function xPointsAway(rf: OrbitViewRotatingFrame): boolean {
  return rf.origin === rf.secondary;
}

/** ミッションの時計の時刻 `missionT` の、組のもう一方の天体の位置（回転座標系。位置の列が無ければ null） */
export function partnerAt(rf: OrbitViewRotatingFrame, missionT: number): Vec3 | null {
  const path = partnerOf(rf)?.path;
  return path ? vecAt(path.t_s, path.position_m, missionT) : null;
}

/** 区間 `phase` の時刻 `t`（区間の始めからの秒）の組のもう一方の天体の位置 */
export function partnerAtPhase(
  view: OrbitView,
  rf: OrbitViewRotatingFrame,
  phase: number,
  t: number,
): Vec3 | null {
  return partnerAt(rf, missionTime(view.phases[phase], t));
}

/** 原点のまわりを回る天体の、時刻の位置（名前つき） */
export interface CompanionNow {
  body: OrbitViewRotatingBody;
  at: Vec3;
}

/** 区間 `phase` の時刻 `t`（区間の始めからの秒）の、原点のまわりを回る天体の位置（API が区間ごとに出す位置の列から） */
export function companionsNow(
  rf: OrbitViewRotatingFrame,
  phase: number,
  t: number,
): CompanionNow[] {
  return (rotatingPhase(rf, phase)?.companions ?? []).flatMap((c) => {
    const body = byRole(rf, "companion").find((b) => b.body === c.body);
    const at = vecAt(c.t_s, c.position_m, t);
    return body && at ? [{ body, at }] : [];
  });
}

/** 3 次元の点を x–y 平面に射影する（z を捨てる。回転座標系の z は組の公転の角運動量の向きなので、x–y が公転面） */
export function toPlane(points: readonly Vec3[]): Pt[] {
  return points.map((p) => [p[0], p[1]]);
}

/** 平面の長方形（中心と、x と y の半幅） */
export interface Bounds {
  cx: number;
  cy: number;
  hx: number;
  hy: number;
}

/** 図の窓（見えている範囲。縦横比は描く区画で決まる。`plane-window` の `windowOf`） */
export type Window = Bounds;

/** 窓の余白（点の広がりに対する比） */
const WINDOW_MARGIN = 1.12;

/** 点の列（と原点）を、余白を付けて収める範囲。少なくとも原点から `floor`（原点の天体の半径など）までは入れる */
export function planeBounds(points: readonly Pt[], floor: number): Bounds {
  let [x0, x1, y0, y1] = [0, 0, 0, 0];
  for (const [x, y] of points) {
    x0 = Math.min(x0, x);
    x1 = Math.max(x1, x);
    y0 = Math.min(y0, y);
    y1 = Math.max(y1, y);
  }
  const half = (lo: number, hi: number) =>
    Math.max(((hi - lo) / 2 || 0) * WINDOW_MARGIN, floor * WINDOW_MARGIN, 1);
  return { cx: (x0 + x1) / 2, cy: (y0 + y1) / 2, hx: half(x0, x1), hy: half(y0, y1) };
}

/** 目盛りの間隔の候補（1・2・5 の 10 のべき乗倍）から、区間 [lo, hi] に `target` 個ほど並ぶ間隔で、間隔の倍数の値を返す */
export function niceTicks(lo: number, hi: number, target = 4): number[] {
  const span = hi - lo;
  if (!(span > 0)) return [];
  const raw = span / target;
  const pow = 10 ** Math.floor(Math.log10(raw));
  const step = ([1, 2, 5, 10].map((k) => k * pow).find((s) => s >= raw) ?? raw) || raw;
  const first = Math.ceil(lo / step);
  const last = Math.floor(hi / step);
  return Array.from({ length: last - first + 1 }, (_, k) => (first + k) * step);
}

/**
 * 組のもう一方の天体が図の外にあるとき、原点からその向きへ描く矢印の終点（窓の縁の手前）。
 * 窓の中にあれば null（記号を位置に描く）。平面の向きが 0（z 軸の向き）なら null。原点が窓の外（窓を動かしたとき）も null。
 */
export function edgeArrow(origin: Pt, target: Pt, window: Window, inset = 0.9): Pt | null {
  const dx = target[0] - origin[0];
  const dy = target[1] - origin[1];
  if (inWindow(window, target) || !inWindow(window, origin) || Math.hypot(dx, dy) === 0)
    return null;
  // 原点から向きへ進んで、窓の境に着くまでの長さ（0 でない成分の上の境のうち近いほう）
  const reach = (d: number, o: number, c: number, half: number) =>
    d === 0 ? Number.POSITIVE_INFINITY : (c + Math.sign(d) * half - o) / d;
  const k =
    Math.min(
      reach(dx, origin[0], window.cx, window.hx),
      reach(dy, origin[1], window.cy, window.hy),
    ) * inset;
  return [origin[0] + dx * k, origin[1] + dy * k];
}
