/**
 * 描く区間と時刻から、3D・地上軌跡に渡す形を作る（純粋な関数。`view-model.ts` の部品を組み合わせるだけ）。
 * 3D の座標は中心天体の半径を 1 とした値（API の位置 [m] を半径で割る）。時刻は区間の始めからの秒。
 */
import type { OrbitView, OrbitViewFrame } from "@/api/types";
import { eclipsesWithin, type TimeWindow } from "./drawn-span";
import type { TrackLayer } from "./GroundTrackMap";
import { stationTone } from "./overlay-model";
import {
  bodiesOf,
  bodyOf,
  currentLast,
  eclipseAt,
  eclipseLinesTrack,
  isMuted,
  type LonLat,
  missionTime,
  phasePath,
  phaseTone,
  scale3,
  subSatellitePoint,
  sunDirection,
  trackLinesBetween,
  type Vec3,
  vecAt,
} from "./view-model";

/** フレームの中心天体の赤道半径 [m]（`bodies` の役割が中心のもの。無ければ null） */
export function centralRadius(view: OrbitView, frame: OrbitViewFrame): number | null {
  const r = bodyOf(bodiesOf(view, frame), "central")?.radius.si;
  return r !== undefined && r > 0 ? r : null;
}

/** 描く区間の軌道（サンプルのある区間だけ） */
export function phasePaths(view: OrbitView, enabled: readonly number[]) {
  return enabled.flatMap((index) => {
    const path = view.phases[index]?.path;
    return path ? phasePath(view, index, path) : [];
  });
}

/**
 * 地上軌跡の層（描く区間ごと。軌跡の無い区間は出さない）。範囲 `within` があれば、時刻を動かす区間は全体を淡く（軌跡だけ）、
 * 範囲の中の軌跡・蝕・可視を濃く重ねる。
 */
export function trackLayers(
  view: OrbitView,
  enabled: readonly number[],
  showStations: boolean,
  current: number | null,
  within: TimeWindow | null = null,
): TrackLayer[] {
  const order = currentLast(
    enabled.map((index) => ({ index })),
    current,
  );
  return order.flatMap(({ index }) => {
    const phase = view.phases[index];
    const track = phase?.ground_track;
    if (!track) return [];
    const w = index === current ? within : null;
    const line = { index, muted: isMuted(index, current), tone: phaseTone(index) };
    const whole = track.segments as LonLat[][];
    return [
      ...(w ? [{ ...line, outside: true, segments: whole, eclipses: [], visibility: [] }] : []),
      {
        ...line,
        segments: w ? trackLinesBetween(track, w.from, w.to) : whole,
        eclipses: eclipseLinesTrack(track, eclipsesWithin(view.eclipses, w), index, phase.central),
        visibility: showStations
          ? (phase?.earth_overlay?.visibility ?? []).map((station) => ({
              id: station.station_id,
              tone: stationTone(view.stations.findIndex((s) => s.id === station.station_id)),
              segments: station.intervals.flatMap((iv) =>
                trackLinesBetween(
                  track,
                  Math.max(iv.start_s, w?.from ?? iv.start_s),
                  Math.min(iv.end_s, w?.to ?? iv.end_s),
                ),
              ),
            }))
          : [],
      },
    ];
  });
}

/** 時刻 `t` の衛星の位置（半径を 1 とした座標）。区間に軌道が無ければ null */
export function satelliteAt(
  view: OrbitView,
  phase: number,
  t: number,
  radius: number,
): { position: Vec3; tone: ReturnType<typeof phaseTone> } | null {
  const path = view.phases[phase]?.path;
  const p = path ? vecAt(path.t_s, path.position_m, t) : null;
  return p ? { position: scale3([p], 1 / radius)[0] ?? p, tone: phaseTone(phase) } : null;
}

/** 時刻 `t` の太陽の向きと、その時刻が本影の中か（太陽の位置の列が無ければ null） */
export function sunAt(
  view: OrbitView,
  frame: OrbitViewFrame,
  phase: number,
  t: number,
): { dir: Vec3; inEclipse: boolean } | null {
  const dir = sunDirection(bodiesOf(view, frame), missionTime(view.phases[phase], t));
  return dir ? { dir, inEclipse: eclipseAt(view.eclipses, phase, t) === "umbra" } : null;
}

/** 時刻 `t` の直下点（軌跡の無い区間は null） */
export function pointAt(
  view: OrbitView,
  phase: number,
  t: number,
): { lonLat: LonLat; tone: ReturnType<typeof phaseTone> } | null {
  const track = view.phases[phase]?.ground_track;
  const lonLat = track ? subSatellitePoint(track, t) : null;
  return lonLat ? { lonLat, tone: phaseTone(phase) } : null;
}
