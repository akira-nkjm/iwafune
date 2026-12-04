import { useMemo } from "react";
import type { OrbitView, OrbitViewBody, OrbitViewFrame, OrbitViewPath } from "@/api/types";
import { localized, useT } from "@/i18n";
import { EquiPlane } from "./EquiPlane";
import {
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
import { type PlaneDim, planeWindow, toPlane } from "./rotating-model";
import { eclipseLines3d, phaseTone, scale3, type Vec3 } from "./view-model";

/** 3D の場面の大きさ（軌道の広がりを、場面の座標でこの値にそろえる） */
const SCENE_EXTENT = 10;
/** 3D の太陽の球の、場面の広がりに対する比の下限（実際の大きさは見えないほど小さいので、図の目印として下げ止める） */
const SUN_MIN_RATIO = 0.012;

interface DrawingProps {
  view: OrbitView;
  paths: readonly { index: number; path: OrbitViewPath }[];
  planets: readonly PlanetNow[];
  marks: readonly HelioMark[];
  sun: OrbitViewBody | undefined;
  /** 時刻の宇宙機の位置（黄道の座標）。時刻を動かす区間が無ければ null */
  craft: Vec3 | null;
  current: number | null;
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
}: {
  view: OrbitView;
  frame: OrbitViewFrame;
  enabled: readonly number[];
  current: number | null;
  t: number;
  dim: PlaneDim;
}) {
  const m = useT().conditions.viewer;
  const sun = helioCentral(view, frame);
  const rings = useMemo(() => helioPlanets(view, frame), [view, frame]);
  const marks = useMemo(() => helioMarks(view, frame, enabled), [view, frame, enabled]);
  const paths = useMemo(() => shownEclipticPaths(view, enabled), [view, enabled]);
  const planets = planetsNow(view, rings, current, t);
  const craft = current === null ? null : spacecraftAt(view, current, t);
  const props: DrawingProps = { view, paths, planets, marks, sun, craft, current };
  return dim === "plane" ? (
    <div className="overflow-hidden rounded-control border border-line">
      <PlaneDrawing {...props} />
    </div>
  ) : (
    <section
      aria-label={m.helio.space}
      data-testid="orbit-3d"
      className="relative h-[min(60vh,560px)] min-h-[320px] overflow-hidden rounded-control border border-line"
    >
      <SpaceDrawing {...props} />
    </section>
  );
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

function PlaneDrawing({ view, paths, planets, marks, sun, craft, current }: DrawingProps) {
  const m = useT().conditions.viewer.helio;
  const layers = useMemo(
    () =>
      paths.map(({ index, path }) => ({
        index,
        tone: phaseTone(index),
        points: toPlane(path.position_m),
        eclipses: eclipseLines3d(path, view.eclipses, index).map((l) => ({
          kind: l.kind,
          points: toPlane(l.points),
        })),
      })),
    [paths, view.eclipses],
  );
  const rings = useMemo(() => planets.map((p) => toPlane(p.planet.ring)), [planets]);
  const window = useMemo(
    () =>
      planeWindow(
        [
          ...layers.flatMap((l) => l.points),
          ...rings.flat(),
          ...toPlane(marks.map((mk) => mk.position)),
        ],
        sun?.radius.si ?? 0,
      ),
    [layers, rings, marks, sun],
  );
  return (
    <EquiPlane
      testPrefix="helio"
      label={m.plane}
      axes={{ x: m.axisX, y: m.axisY }}
      layers={layers}
      rings={rings}
      marks={marks.map((mk) => ({
        key: mk.key,
        name: markName(m.mark, mk),
        point: [mk.position[0], mk.position[1]],
      }))}
      origin={{
        name: sun ? localized(sun.name.label, sun.name.label_en) : "",
        radius: sun?.radius.si ?? 0,
        tone: "gold",
      }}
      bodies={planets.map(({ planet, at }) => ({
        key: planet.body,
        name: localized(planet.name.label, planet.name.label_en),
        point: at ? [at[0], at[1]] : null,
      }))}
      satellite={
        craft && current !== null ? { point: [craft[0], craft[1]], tone: phaseTone(current) } : null
      }
      window={window}
    />
  );
}

function SpaceDrawing({ view, paths, planets, marks, sun, craft, current }: DrawingProps) {
  // 場面の座標は、軌道の広がりを SCENE_EXTENT にそろえる（拡大率を掛けるだけ。太陽は目印として下げ止めた大きさで描く）
  const k = useMemo(() => {
    const far = Math.max(
      ...paths.map(({ path }) => reach(path.position_m)),
      ...planets.map(({ planet }) => reach(planet.ring)),
      0,
    );
    return far > 0 ? SCENE_EXTENT / far : 1;
  }, [paths, planets]);
  const layers = useMemo(
    () =>
      paths.map(({ index, path }) => ({
        index,
        tone: phaseTone(index),
        points: scale3(path.position_m, k),
        eclipses: eclipseLines3d(path, view.eclipses, index).map((l) => ({
          kind: l.kind,
          points: scale3(l.points, k),
        })),
      })),
    [paths, view.eclipses, k],
  );
  const rings = useMemo(() => planets.map((p) => scale3(p.planet.ring, k)), [planets, k]);
  const markPoints = useMemo(
    () =>
      scale3(
        marks.map((mk) => mk.position),
        k,
      ),
    [marks, k],
  );
  const here = planets.flatMap(({ at }) => (at ? scale3([at], k) : []));
  return (
    <LazySpaceView
      layers={layers}
      extent={SCENE_EXTENT}
      graticule={false}
      sun={null}
      central={{
        radius: Math.max((sun?.radius.si ?? 0) * k, SCENE_EXTENT * SUN_MIN_RATIO),
        tone: "gold",
      }}
      rings={rings}
      marks={markPoints}
      bodies={here}
      satellite={
        craft && current !== null
          ? { position: scale3([craft], k)[0] ?? craft, tone: phaseTone(current) }
          : null
      }
    />
  );
}

/** 3D の図に添える天体の名前の一覧（3D は名前を描けないので、太陽と惑星の名前を文字で挙げる） */
export function HelioBodyNames({ view, frame }: { view: OrbitView; frame: OrbitViewFrame }) {
  const m = useT().conditions.viewer.helio;
  const sun = helioCentral(view, frame);
  const names = [sun, ...helioPlanets(view, frame)]
    .flatMap((b) => (b ? [localized(b.name.label, b.name.label_en)] : []))
    .join(", ");
  return (
    <p className="text-ink-3 text-xs" data-testid="helio-bodies">
      {m.bodies}: {names}
    </p>
  );
}
