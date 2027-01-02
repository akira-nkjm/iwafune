import { useMemo } from "react";
import type { OrbitViewEclipse, OrbitViewPath } from "@/api/types";
import { eclipsesWithin, type TimeWindow } from "./drawn-span";
import {
  eclipseLines3d,
  orbitLayers,
  phaseTone,
  sliceByTime,
  type Vec3,
  vecAt,
} from "./view-model";

/**
 * 描く区間の軌道の層（`orbitLayers`）と、時刻を動かす区間を「描く期間」（`window`）で分けた層。
 * - `layers`: 期間の全体。図の縮尺はこれに合わせる（時刻が進んでも同じ配列なので、縮尺は変わらない）
 * - `drawn`: 図に渡す層。`window` があれば、時刻を動かす区間は全体を淡く（`outside`。蝕は描かない）、範囲の中だけを濃く重ねる
 *
 * `paths` と `transform` は、時刻が変わっても同じものを渡す。
 */
export function useWindowedLayers<P>(
  paths: readonly { index: number; path: OrbitViewPath }[],
  eclipses: readonly OrbitViewEclipse[],
  transform: (points: readonly Vec3[]) => P[],
  current: number | null,
  window: TimeWindow | null,
) {
  const layers = useMemo(
    () => orbitLayers(paths, eclipses, transform, current),
    [paths, eclipses, transform, current],
  );
  const pale = useMemo(
    () => layers.map((l) => (l.index === current ? { ...l, outside: true, eclipses: [] } : l)),
    [layers, current],
  );
  const { from, to } = window ?? { from: null, to: null };
  const front = useMemo(() => {
    if (from === null || to === null) return [];
    const within = eclipsesWithin(eclipses, { from, to });
    return paths
      .filter((p) => p.index === current)
      .map(({ index, path }) => ({
        index,
        muted: false,
        tone: phaseTone(index),
        points: transform(sliceByTime(path.t_s, path.position_m, from, to, vecAt)),
        eclipses: eclipseLines3d(path, within, index).map(({ kind, points }) => ({
          kind,
          points: transform(points),
        })),
      }));
  }, [paths, eclipses, transform, current, from, to]);
  const drawn = useMemo(
    () => (front.length > 0 ? [...pale, ...front] : layers),
    [layers, pale, front],
  );
  return { layers, drawn };
}
