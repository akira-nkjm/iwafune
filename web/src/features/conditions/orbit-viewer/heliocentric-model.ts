/**
 * 日心の見方（太陽が中心のフレーム）の描画用の変換（DOM・three.js を使わない純粋な関数）。
 * 座標変換も物理もしない: 黄道の座標（J2000 平均黄道）・惑星の位置の列・印の位置は API（`OrbitView`）が返した値で、
 * ここは図に出す部分の切り出しと、ミッションの時計の時刻での位置の引き（サンプルの間の線形補間）だけ。
 * 惑星の列はミッションの時計、区間の軌道は区間の始めからの秒なので、区間の時刻には `missionTime`（`start_s` を足す）を使う。
 */
import type {
  CentralBody,
  OrbitView,
  OrbitViewBody,
  OrbitViewBodyRole,
  OrbitViewEventKind,
  OrbitViewFrame,
  OrbitViewName,
  OrbitViewPath,
  OrbitViewPhase,
} from "@/api/types";
import { type Fit, fittedLayers } from "./fit";
import {
  bodiesOf,
  isMuted,
  missionTime,
  type PhasePath,
  phasePath,
  type Vec3,
  vecAt,
} from "./view-model";

/** 区間 `index` の軌道を、黄道の座標にした `OrbitViewPath`（時刻・周期の別は元の区間のまま）。黄道の座標が無い・時刻と合わなければ null */
export function eclipticPath(view: OrbitView, index: number): OrbitViewPath | null {
  const path = view.phases[index]?.path;
  const ecliptic = path?.ecliptic_m;
  if (!path || !ecliptic || ecliptic.length !== path.t_s.length) return null;
  return { ...path, position_m: ecliptic, ecliptic_m: null };
}

/** フレームの天体のうち、役割が `role` のもの（API が付けた役割。名前では選ばない） */
export function bodiesByRole(
  view: OrbitView,
  frame: OrbitViewFrame,
  role: OrbitViewBodyRole,
): OrbitViewBody[] {
  return (bodiesOf(view, frame)?.bodies ?? []).filter((b) => b.role === role);
}

/** 日心の図に描く惑星 1 つ: 軌道の輪（黄道の座標）と、ミッションの時計の時刻の列 */
export interface HelioPlanet {
  body: CentralBody;
  name: OrbitViewName;
  /** ミッションの時計の秒（昇順） */
  t_s: readonly number[];
  /** 黄道の座標 [m]（`t_s` と同じ添字） */
  ring: readonly Vec3[];
}

/** 日心のフレームの惑星（位置の列に黄道の座標があるものだけ） */
export function helioPlanets(view: OrbitView, frame: OrbitViewFrame): HelioPlanet[] {
  return bodiesByRole(view, frame, "other").flatMap((b) => {
    const path = b.path;
    const ring = path?.ecliptic_m;
    if (!path || !ring || ring.length !== path.t_s.length) return [];
    return [{ body: b.body, name: b.name, t_s: path.t_s, ring }];
  });
}

/** 日心のフレームの中心の天体（太陽）。無ければ undefined */
export function helioCentral(view: OrbitView, frame: OrbitViewFrame): OrbitViewBody | undefined {
  return bodiesByRole(view, frame, "central")[0];
}

/** ミッションの時計の時刻 `missionT` の惑星の位置（サンプルの間は線形補間。時刻が列の外なら端の点） */
export function planetAt(planet: HelioPlanet, missionT: number): Vec3 | null {
  return vecAt(planet.t_s, planet.ring, missionT);
}

/** 区間 `phase` の時刻 `t`（区間の始めからの秒）の惑星の位置 */
export function planetAtPhase(
  view: OrbitView,
  planet: HelioPlanet,
  phase: number,
  t: number,
): Vec3 | null {
  return planetAt(planet, missionTime(view.phases[phase], t));
}

/** 区間 `phase` の時刻 `t` の宇宙機の位置（黄道の座標。区間に黄道の座標が無ければ null） */
export function spacecraftAt(view: OrbitView, phase: number, t: number): Vec3 | null {
  const path = eclipticPath(view, phase);
  return path ? vecAt(path.t_s, path.position_m, t) : null;
}

/** 宇宙機から地球への見通しの線（黄道の座標）と、太陽に隠れているか */
export interface EarthSight {
  from: Vec3;
  to: Vec3;
  blocked: boolean;
}

/** 区間の時刻 `t` に、地球が太陽に隠れているか（API の区間を引く。見通しを出さない区間は null） */
export function earthHiddenAt(phase: OrbitViewPhase | undefined, t: number): boolean | null {
  const sight = phase?.earth_sight;
  return sight ? sight.hidden.some((h) => h.start_s <= t && t <= h.end_s) : null;
}

/** 区間 `phase` の時刻 `t` の、宇宙機から地球への見通しの線（端は図に描く宇宙機と地球の位置。どれかが無ければ null） */
export function earthSightAt(
  view: OrbitView,
  planets: readonly PlanetNow[],
  phase: number | null,
  t: number,
): EarthSight | null {
  if (phase === null) return null;
  const blocked = earthHiddenAt(view.phases[phase], t);
  const from = spacecraftAt(view, phase, t);
  const to = planets.find((p) => p.planet.body === "earth")?.at;
  return blocked !== null && from && to ? { from, to, blocked } : null;
}

/** 日心の図の印（出発・通過・到着。描く区間のもの） */
export interface HelioMark {
  key: string;
  kind: OrbitViewEventKind;
  /** 属する区間（`OrbitView::phases` の添字） */
  phase: number;
  /** マヌーバの表示名 */
  name: string;
  /** 通過・到着の天体（出発は出発の前の天体）の名前 */
  body: OrbitViewName;
  position: Vec3;
}

/** 描く区間にある印のうち、中心が `frame` の天体で、黄道の座標があるもの */
export function helioMarks(
  view: OrbitView,
  frame: OrbitViewFrame,
  enabled: readonly number[],
): HelioMark[] {
  return view.events.flatMap((e, i) =>
    e.phase !== null && enabled.includes(e.phase) && e.central === frame.central && e.ecliptic_m
      ? [
          {
            key: `${i}`,
            kind: e.kind,
            phase: e.phase,
            name: e.name,
            body: e.body_name,
            position: e.ecliptic_m,
          },
        ]
      : [],
  );
}

/** 点の列の、原点からの距離の最大（図の大きさを決める。3D の座標を収める拡大率に使う） */
export function reach(points: readonly Vec3[]): number {
  let max = 0;
  for (const p of points) max = Math.max(max, Math.hypot(p[0], p[1], p[2]));
  return max;
}

/** 3D の場面の大きさ（収める軌道の広がりを、場面の座標でこの値にそろえる） */
export const SCENE_EXTENT = 10;

/**
 * 3D の場面の拡大率: 収める区間の軌道（`fittedLayers`）と惑星の軌道の輪の広がりを `SCENE_EXTENT` にそろえる。
 * 選んだ区間に合わせるときは、ほかの区間を描いても描かなくても変わらない。
 */
export function sceneScale(
  paths: readonly Pick<PhasePath, "index" | "path">[],
  rings: readonly (readonly Vec3[])[],
  current: number | null,
  fit: Fit,
): number {
  const layers = paths.map(({ index, path }) => ({
    muted: isMuted(index, current),
    points: path.position_m,
  }));
  const far = Math.max(
    ...fittedLayers(layers, fit).map((l) => reach(l.points)),
    ...rings.map(reach),
    0,
  );
  return far > 0 ? SCENE_EXTENT / far : 1;
}

/** 描く区間の黄道の座標の軌道（黄道の座標が無い区間は出さない） */
export function shownEclipticPaths(view: OrbitView, enabled: readonly number[]): PhasePath[] {
  return enabled.flatMap((index) => {
    const path = eclipticPath(view, index);
    return path ? phasePath(view, index, path) : [];
  });
}

/** 描く惑星 1 つの、時刻の位置つきの形 */
export interface PlanetNow {
  planet: HelioPlanet;
  /** 時刻の位置（時刻を動かす区間が無ければ null） */
  at: Vec3 | null;
}

/** 惑星の、区間 `phase` の時刻 `t` の位置（時刻を動かす区間が無ければ位置は null） */
export function planetsNow(
  view: OrbitView,
  planets: readonly HelioPlanet[],
  phase: number | null,
  t: number,
): PlanetNow[] {
  return planets.map((planet) => ({
    planet,
    at: phase === null ? null : planetAtPhase(view, planet, phase, t),
  }));
}
