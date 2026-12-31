import { type ReactNode, useCallback, useMemo } from "react";
import type {
  OrbitView,
  OrbitViewBody,
  OrbitViewFrame,
  OrbitViewName,
  OrbitViewPath,
} from "@/api/types";
import { localized, useT } from "@/i18n";
import { heliocentricAxes } from "./axis-ends";
import type { TimeWindow } from "./drawn-span";
import { EquiPlane } from "./EquiPlane";
import { type Fit, fitKey, fittedLayers } from "./fit";
import {
  type EarthSight,
  earthSightAt,
  type HelioMark,
  helioCentral,
  helioMarks,
  helioPlanets,
  type PlanetNow,
  planetsNow,
  reach,
  shownEclipticPaths,
  spacecraftAt,
} from "./heliocentric-model";
import { LazySpaceView } from "./LazySpaceView";
import { type PlaneDim, planeBounds, toPlane } from "./rotating-model";
import { useWindowedLayers } from "./use-windowed-layers";
import { isMuted, phaseTone, scale3, type Vec3 } from "./view-model";

/** 3D の場面の大きさ（軌道の広がりを、場面の座標でこの値にそろえる） */
const SCENE_EXTENT = 10;
/** 3D の太陽の球の、場面の広がりに対する比の下限（実際の大きさは見えないほど小さいので、図の目印として下げ止める） */
const SUN_MIN_RATIO = 0.012;

interface DrawingProps {
  view: OrbitView;
  paths: readonly { index: number; path: OrbitViewPath }[];
  planets: readonly PlanetNow[];
  /** 惑星の軌道の輪（黄道の座標。時刻が進んでも同じ配列） */
  rings: readonly (readonly Vec3[])[];
  marks: readonly HelioMark[];
  sun: OrbitViewBody | undefined;
  /** 時刻の宇宙機の位置（黄道の座標）。時刻を動かす区間が無ければ null */
  craft: Vec3 | null;
  sight: EarthSight | null;
  current: number | null;
  fit: Fit;
  /** 時刻を動かす区間を濃く描く範囲（全体なら null） */
  within: TimeWindow | null;
  fitKey: string;
  tools?: ReactNode;
}

/**
 * 日心の描画（黄道面の平面か 3D）。座標・惑星の位置の列・印は API の値で、ここは描画に渡す形への並べ替えと、
 * 時刻（区間の始めからの秒）をミッションの時計に直して惑星の位置を引くことだけ。
 */
export function HeliocentricDrawing({
  view,
  frame,
  enabled,
  current,
  t,
  dim,
  fit,
  within,
  tools,
}: {
  view: OrbitView;
  frame: OrbitViewFrame;
  enabled: readonly number[];
  current: number | null;
  t: number;
  dim: PlaneDim;
  /** 縮尺を合わせる相手（惑星の軌道はいつも収める） */
  fit: Fit;
  /** 時刻を動かす区間を濃く描く範囲（全体なら null） */
  within: TimeWindow | null;
  tools?: ReactNode;
}) {
  const m = useT().conditions.viewer;
  const sun = helioCentral(view, frame);
  const orbits = useMemo(() => helioPlanets(view, frame), [view, frame]);
  const rings = useMemo(() => orbits.map((p) => p.ring), [orbits]);
  const marks = useMemo(() => helioMarks(view, frame, enabled), [view, frame, enabled]);
  const paths = useMemo(() => shownEclipticPaths(view, enabled), [view, enabled]);
  const planets = planetsNow(view, orbits, current, t);
  const craft = current === null ? null : spacecraftAt(view, current, t);
  const sight = earthSightAt(view, planets, current, t);
  const props: DrawingProps = {
    view,
    paths,
    planets,
    rings,
    marks,
    sun,
    craft,
    sight,
    current,
    fit,
    within,
    fitKey: fitKey(fit, current, enabled),
    tools,
  };
  return dim === "plane" ? (
    <div className="min-h-0 flex-1 overflow-hidden rounded-control border border-line">
      <PlaneDrawing {...props} />
    </div>
  ) : (
    <section
      aria-label={m.helio.space}
      data-testid="orbit-3d"
      className="relative min-h-0 flex-1 overflow-hidden rounded-control border border-line"
    >
      <SpaceDrawing {...props} />
    </section>
  );
}

/** 天体の表示名 */
function bodyName(b: { name: OrbitViewName }) {
  return localized(b.name.label, b.name.label_en);
}

/** 印の名前（出発・通過・到着の別と天体の名前を添える） */
function markName(
  m: ReturnType<typeof useT>["conditions"]["viewer"]["helio"]["mark"],
  mk: HelioMark,
) {
  const body = localized(mk.body.label, mk.body.label_en);
  switch (mk.kind) {
    case "maneuver":
      return m.maneuver(mk.name, body);
    case "flyby":
      return m.flyby(mk.name, body);
    case "arrival":
      return m.arrival(mk.name, body);
  }
}

function PlaneDrawing({
  view,
  paths,
  planets,
  rings: orbits,
  marks,
  sun,
  craft,
  sight,
  current,
  fit,
  within,
  tools,
}: DrawingProps) {
  const m = useT().conditions.viewer.helio;
  const { layers, drawn } = useWindowedLayers(paths, view.eclipses, toPlane, current, within);
  const rings = useMemo(() => orbits.map(toPlane), [orbits]);
  const bounds = useMemo(
    () =>
      planeBounds(
        [
          ...fittedLayers(layers, fit).flatMap((l) => l.points),
          ...rings.flat(),
          ...toPlane(
            marks
              .filter((mk) => fit === "all" || !isMuted(mk.phase, current))
              .map((mk) => mk.position),
          ),
        ],
        sun?.radius.si ?? 0,
      ),
    [layers, rings, marks, sun, fit, current],
  );
  return (
    <EquiPlane
      testPrefix="helio"
      label={m.plane}
      axes={{ x: m.axisX, y: m.axisY }}
      layers={drawn}
      rings={rings}
      marks={marks.map((mk) => ({
        key: mk.key,
        name: markName(m.mark, mk),
        point: [mk.position[0], mk.position[1]],
      }))}
      origin={{
        name: sun ? bodyName(sun) : "",
        radius: sun?.radius.si ?? 0,
        tone: "gold",
      }}
      bodies={planets.map(({ planet, at }) => ({
        key: planet.body,
        name: bodyName(planet),
        point: at ? [at[0], at[1]] : null,
      }))}
      satellite={
        craft && current !== null ? { point: [craft[0], craft[1]], tone: phaseTone(current) } : null
      }
      sight={
        sight && {
          from: [sight.from[0], sight.from[1]],
          to: [sight.to[0], sight.to[1]],
          blocked: sight.blocked,
        }
      }
      bounds={bounds}
      tools={tools}
    />
  );
}

function SpaceDrawing({
  view,
  paths,
  planets,
  rings: orbits,
  marks,
  sun,
  craft,
  sight,
  current,
  fit,
  within,
  fitKey: key,
  tools,
}: DrawingProps) {
  const viewer = useT().conditions.viewer;
  const m = viewer.helio;
  // 場面の座標は、軌道の広がりを SCENE_EXTENT にそろえる（拡大率を掛けるだけ。太陽は目印として下げ止めた大きさで描く）
  const k = useMemo(() => {
    const far = Math.max(
      ...paths.map(({ path }) => reach(path.position_m)),
      ...orbits.map(reach),
      0,
    );
    return far > 0 ? SCENE_EXTENT / far : 1;
  }, [paths, orbits]);
  const scaled = useCallback((points: readonly Vec3[]) => scale3(points, k), [k]);
  const { layers, drawn } = useWindowedLayers(paths, view.eclipses, scaled, current, within);
  const rings = useMemo(() => orbits.map((ring) => scale3(ring, k)), [orbits, k]);
  const extent = useMemo(
    () =>
      Math.max(...[...fittedLayers(layers, fit).map((l) => l.points), ...rings].map(reach), 0) ||
      SCENE_EXTENT,
    [layers, fit, rings],
  );
  const one = (p: Vec3) => scale3([p], k)[0] ?? p;
  return (
    <LazySpaceView
      layers={drawn}
      extent={extent}
      fit={fit}
      fitKey={key}
      tools={tools}
      graticule={false}
      axes={heliocentricAxes(viewer)}
      sun={null}
      central={{
        radius: Math.max((sun?.radius.si ?? 0) * k, extent * SUN_MIN_RATIO),
        tone: "gold",
        name: sun ? bodyName(sun) : undefined,
      }}
      rings={rings}
      marks={marks.map((mk) => ({
        name: markName(m.mark, mk),
        position: one(mk.position),
        muted: isMuted(mk.phase, current),
      }))}
      bodies={planets.flatMap(({ planet, at }) =>
        at ? [{ name: bodyName(planet), position: one(at) }] : [],
      )}
      sight={sight && { ...sight, from: one(sight.from), to: one(sight.to) }}
      satellite={
        craft && current !== null ? { position: one(craft), tone: phaseTone(current) } : null
      }
    />
  );
}
