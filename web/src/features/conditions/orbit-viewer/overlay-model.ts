// 軌道の時刻で API の可視・自転・読み出しを引く。

import type { OrbitViewPhase, OrbitViewStation } from "@/api/types";
import { bracket, phaseTone, type Vec3 } from "./view-model";

export interface OverlayOptions {
  stations: boolean;
  footprint: boolean;
}

/** 補間しない表示（時刻の文字・輪郭）に使う一番近いサンプル。 */
export function sampleIndex(phase: OrbitViewPhase | undefined, t: number) {
  const { i, f } = bracket(phase?.path?.t_s ?? [], t);
  return f < 0.5 ? i : i + 1;
}

/** 描画用の線形補間。API の自転角は周回で折り返さない。 */
export function rotationAt(phase: OrbitViewPhase | undefined, t: number) {
  if (!phase?.earth_overlay || !phase.path) return 0;
  const { i, f } = bracket(phase.path.t_s, t);
  const a = phase.earth_overlay.rotation_rad[i] ?? 0;
  const b = phase.earth_overlay.rotation_rad[i + 1] ?? a;
  return a + (b - a) * f;
}

/** API の局の順序を地図、凡例、3D で共有する。 */
export const stationTone = phaseTone;

export function visibleStationsAt(
  phase: OrbitViewPhase | undefined,
  stations: readonly OrbitViewStation[],
  t: number,
) {
  const visible = new Set(
    phase?.earth_overlay?.visibility
      .filter((s) => s.intervals.some((iv) => iv.start_s <= t && t <= iv.end_s))
      .map((s) => s.station_id),
  );
  return stations.filter((s) => visible.has(s.id));
}

export function footprintsAt(
  phase: OrbitViewPhase | undefined,
  stations: readonly OrbitViewStation[],
  t: number,
) {
  const overlay = phase?.earth_overlay;
  if (!overlay) return [];
  const i = sampleIndex(phase, t);
  return overlay.footprints.flatMap((f) => {
    const radius = f.radius_rad[i];
    const outline = f.map_outline[i];
    if (!radius || !outline) return [];
    return [
      {
        id: f.station_ids[0],
        radius,
        outline,
        mapUnitsPerDeg: overlay.map_units_per_deg,
        tone: stationTone(stations.findIndex((s) => s.id === f.station_ids[0])),
      },
    ];
  });
}

export interface SurfaceOverlay {
  rotation: number;
  stations: {
    id: string;
    fixed: Vec3;
    tone: ReturnType<typeof stationTone>;
    visible: boolean;
  }[];
  footprints: ReturnType<typeof footprintsAt>;
}

export function surfaceAt(
  phase: OrbitViewPhase | undefined,
  stations: readonly OrbitViewStation[],
  t: number,
  radius: number,
  options: OverlayOptions,
): SurfaceOverlay {
  const visible = visibleStationsAt(phase, stations, t);
  return {
    rotation: rotationAt(phase, t),
    stations:
      options.stations && phase?.earth_overlay
        ? stations.map((s, i) => ({
            id: s.id,
            fixed: [
              s.position_ecef_m[0] / radius,
              s.position_ecef_m[1] / radius,
              s.position_ecef_m[2] / radius,
            ],
            tone: stationTone(i),
            visible: visible.includes(s),
          }))
        : [],
    footprints: options.footprint ? footprintsAt(phase, stations, t) : [],
  };
}
