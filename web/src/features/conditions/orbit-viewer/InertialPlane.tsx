import { type ReactNode, useMemo } from "react";
import type { OrbitView, OrbitViewFrame } from "@/api/types";
import { localized, useT } from "@/i18n";
import type { TimeWindow } from "./drawn-span";
import { EquiPlane } from "./EquiPlane";
import { type Fit, fittedLayers } from "./fit";
import { planeBounds, toPlane } from "./rotating-model";
import { useWindowedLayers } from "./use-windowed-layers";
import { bodiesOf, bodyOf, missionTime, phaseTone, type Vec3, vecAt } from "./view-model";
import { phasePaths } from "./viewer-data";

const flat = (p: Vec3 | null): [number, number] | null => p && [p[0], p[1]];

/**
 * 慣性系の平面: API の慣性座標（J2000 平均赤道）の軌道を x–y（赤道面）に射影した図。中心天体のまわりの軌道と、
 * 太陽の向き（図の外なら縁へ向けた矢印）、時刻の衛星。座標変換はしない（z を捨てるだけ）。
 */
export function InertialPlane({
  view,
  frame,
  enabled,
  current,
  t,
  fit,
  within,
  tools,
}: {
  view: OrbitView;
  frame: OrbitViewFrame;
  enabled: readonly number[];
  current: number | null;
  t: number;
  fit: Fit;
  /** 時刻を動かす区間を濃く描く範囲（全体なら null） */
  within: TimeWindow | null;
  tools?: ReactNode;
}) {
  const m = useT().conditions.viewer.inertial;
  const bodies = bodiesOf(view, frame);
  const origin = bodyOf(bodies, "central");
  const sun = bodyOf(bodies, "sun");
  const paths = useMemo(() => phasePaths(view, enabled), [view, enabled]);
  const { layers, drawn } = useWindowedLayers(paths, view.eclipses, toPlane, current, within);
  const bounds = useMemo(
    () =>
      planeBounds(
        fittedLayers(layers, fit).flatMap((l) => l.points),
        origin?.radius.si ?? 0,
      ),
    [layers, fit, origin],
  );
  const phase = current === null ? undefined : view.phases[current];
  const at = phase?.path ? vecAt(phase.path.t_s, phase.path.position_m as Vec3[], t) : null;
  const toSun =
    phase && sun?.path
      ? vecAt(sun.path.t_s, sun.path.position_m as Vec3[], missionTime(phase, t))
      : null;
  const point = flat(at);
  return (
    <EquiPlane
      testPrefix="inertial"
      label={m.plane}
      axes={{ x: m.axisX, y: m.axisY }}
      layers={drawn}
      rings={NONE}
      marks={NONE}
      origin={{
        name: origin ? localized(origin.name.label, origin.name.label_en) : "",
        radius: origin?.radius.si ?? 0,
      }}
      partner={
        sun ? { name: localized(sun.name.label, sun.name.label_en), point: flat(toSun) } : null
      }
      satellite={point && current !== null ? { point, tone: phaseTone(current) } : null}
      bounds={bounds}
      tools={tools}
    />
  );
}

/** 空の並び（描くたびに作り直すと、軌跡の線の memo が効かない） */
const NONE: readonly never[] = [];
