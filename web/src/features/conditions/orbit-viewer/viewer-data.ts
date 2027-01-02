/**
 * 描く区間と時刻から、3D・地上軌跡に渡す形を作る（純粋な関数。`view-model.ts` の部品を組み合わせるだけ）。
 * 3D の座標は中心天体の半径を 1 とした値（API の位置 [m] を半径で割る）。時刻は区間の始めからの秒。
 */
import type { OrbitView, OrbitViewFrame } from "@/api/types";
import type { TrackLayer } from "./GroundTrackMap";
import { stationTone } from "./overlay-model";
import type { PathLayer } from "./ViewerScene";
import {
  bodiesOf,
  bodyOf,
  currentLast,
  eclipseAt,
  eclipseLinesTrack,
  isMuted,
  type LonLat,
  missionTime,
  orbitLayers,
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

/** 3D の軌道の層（描く区間ごと。半径を 1 とした座標） */
export function pathLayers(
  view: OrbitView,
  enabled: readonly number[],
  radius: number,
  current: number | null,
): PathLayer[] {
  const k = 1 / radius;
  const paths = enabled.flatMap((index) => {
    const path = view.phases[index]?.path;
    return path ? [{ index, path }] : [];
  });
  return orbitLayers(paths, view.eclipses, (points) => scale3(points, k), current);
}

/** 地上軌跡の層（描く区間ごと。軌跡の無い区間は出さない） */
export function trackLayers(
  view: OrbitView,
  enabled: readonly number[],
  showStations: boolean,
  current: number | null,
): TrackLayer[] {
  const order = currentLast(
    enabled.map((index) => ({ index })),
    current,
  );
  return order.flatMap(({ index }) => {
    const phase = view.phases[index];
    const track = phase?.ground_track;
    if (!track) return [];
    return [
      {
        index,
        muted: isMuted(index, current),
        tone: phaseTone(index),
        segments: track.segments as LonLat[][],
        eclipses: eclipseLinesTrack(track, view.eclipses, index),
        visibility: showStations
          ? (phase?.earth_overlay?.visibility ?? []).map((station) => ({
              id: station.station_id,
              tone: stationTone(view.stations.findIndex((s) => s.id === station.station_id)),
              segments: station.intervals.flatMap((iv) =>
                trackLinesBetween(track, iv.start_s, iv.end_s),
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
