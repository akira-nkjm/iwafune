import { useMemo } from "react";
import type { OrbitView, OrbitViewFrame, OrbitViewRotatingFrame } from "@/api/types";
import { localized, useT } from "@/i18n";
import { Empty } from "@/kit/feedback/Empty";
import { Segmented } from "@/kit/selection/Segmented";
import { GroundTrackMap } from "./GroundTrackMap";
import { coastSegments } from "./graticule";
import { HeliocentricDrawing } from "./HeliocentricDrawing";
import { LazySpaceView } from "./LazySpaceView";
import { footprintsAt, type OverlayOptions, surfaceAt } from "./overlay-model";
import { RotatingDrawing } from "./RotatingDrawing";
import type { PlaneDim, ViewMode } from "./rotating-model";
import { sceneExtent } from "./view-model";
import { pathLayers, pointAt, satelliteAt, sunAt, trackLayers } from "./viewer-data";

/** 見方の切り替えの文字 */
export function modeLabel(
  v: ViewMode,
  m: {
    view3d: string;
    viewTrack: string;
    rotating: { view: string };
    helio: { view: string };
  },
) {
  if (v === "space") return m.view3d;
  if (v === "rotating") return m.rotating.view;
  return v === "heliocentric" ? m.helio.view : m.viewTrack;
}

/** 回転座標系の見方の操作: 座標系の選び（2 つ以上あるとき）と、描き方（x–y 平面か 3D） */
export function RotatingControls({
  view,
  indices,
  selected,
  onPick,
  dim,
  onDim,
}: {
  view: OrbitView;
  indices: readonly number[];
  selected: number | undefined;
  onPick: (i: number) => void;
  dim: PlaneDim;
  onDim: (d: PlaneDim) => void;
}) {
  const m = useT().conditions.viewer;
  return (
    <div className="flex flex-wrap gap-2">
      {indices.length > 1 && (
        <Segmented
          size="sm"
          label={m.rotating.frames}
          value={selected === undefined ? null : `${selected}`}
          options={indices.map((i) => {
            const name = view.rotating_frames[i]?.name;
            return { value: `${i}`, label: name ? localized(name.label, name.label_en) : `${i}` };
          })}
          onChange={(v) => onPick(Number.parseInt(v, 10))}
        />
      )}
      <Segmented
        size="sm"
        label={m.rotating.dims}
        value={dim}
        options={[
          { value: "plane", label: m.rotating.dimPlane },
          { value: "3d", label: m.view3d },
        ]}
        onChange={onDim}
      />
    </div>
  );
}

/** 日心の見方の操作: 描き方（黄道面の平面か 3D） */
export function HelioControls({ dim, onDim }: { dim: PlaneDim; onDim: (d: PlaneDim) => void }) {
  const m = useT().conditions.viewer;
  return (
    <Segmented
      size="sm"
      label={m.helio.dims}
      value={dim}
      options={[
        { value: "plane", label: m.helio.dimPlane },
        { value: "3d", label: m.view3d },
      ]}
      onChange={onDim}
    />
  );
}

/** 描画の領域: 3D・地上軌跡・回転座標系・日心。縦の flex の中で残りの高さを使う。描くフェーズが無ければ案内 */
export function Drawing({
  view,
  frame,
  mode,
  enabled,
  current,
  t,
  radius,
  rotating,
  planeDim,
  overlays,
}: {
  view: OrbitView;
  frame: OrbitViewFrame;
  mode: ViewMode | undefined;
  enabled: readonly number[];
  current: number | null;
  t: number;
  radius: number | null;
  rotating: OrbitViewRotatingFrame | undefined;
  planeDim: PlaneDim;
  overlays: OverlayOptions;
}) {
  const m = useT().conditions.viewer;
  if (enabled.length === 0 || mode === undefined)
    return <Empty className="rounded-control border border-line">{m.nothingShown}</Empty>;
  if (mode === "rotating")
    return rotating ? (
      <RotatingDrawing
        view={view}
        frame={rotating}
        enabled={enabled}
        current={current}
        t={t}
        dim={planeDim}
      />
    ) : null;
  if (mode === "heliocentric")
    return (
      <HeliocentricDrawing
        view={view}
        frame={frame}
        enabled={enabled}
        current={current}
        t={t}
        dim={planeDim}
      />
    );
  if (mode === "ground_track")
    return (
      <Track
        view={view}
        frame={frame}
        enabled={enabled}
        current={current}
        t={t}
        overlays={overlays}
      />
    );
  return radius === null ? null : (
    <Space
      view={view}
      frame={frame}
      enabled={enabled}
      current={current}
      t={t}
      radius={radius}
      overlays={overlays}
    />
  );
}

function Track({
  view,
  frame,
  enabled,
  current,
  t,
  overlays,
}: {
  view: OrbitView;
  frame: OrbitViewFrame;
  enabled: readonly number[];
  current: number | null;
  t: number;
  overlays: OverlayOptions;
}) {
  const showStations = overlays.stations;
  const layers = useMemo(
    () => trackLayers(view, enabled, showStations),
    [view, enabled, showStations],
  );
  const phase = current === null ? undefined : view.phases[current];
  const stations = showStations && phase?.earth_overlay ? view.stations : [];
  return (
    <div className="min-h-0 flex-1 overflow-hidden rounded-control border border-line">
      <GroundTrackMap
        coastline={frame.central === "earth" ? view.coastline : []}
        layers={layers}
        stations={stations}
        footprints={overlays.footprint ? footprintsAt(phase, view.stations, t) : []}
        point={current === null ? null : pointAt(view, current, t)}
      />
    </div>
  );
}

function Space({
  view,
  frame,
  enabled,
  current,
  t,
  radius,
  overlays,
}: {
  view: OrbitView;
  frame: OrbitViewFrame;
  enabled: readonly number[];
  current: number | null;
  t: number;
  radius: number;
  overlays: OverlayOptions;
}) {
  const m = useT().conditions.viewer;
  const layers = useMemo(() => pathLayers(view, enabled, radius), [view, enabled, radius]);
  const earth = frame.central === "earth";
  const coast = useMemo(
    () => (earth ? coastSegments(view.coastline_unit_sphere) : []),
    [earth, view.coastline_unit_sphere],
  );
  const extent = useMemo(() => sceneExtent(view, enabled, radius), [view, enabled, radius]);
  return (
    <section
      aria-label={m.scene}
      data-testid="orbit-3d"
      className="relative min-h-0 flex-1 overflow-hidden rounded-control border border-line"
    >
      <LazySpaceView
        layers={layers}
        extent={extent}
        sun={current === null ? null : sunAt(view, frame, current, t)}
        satellite={current === null ? null : satelliteAt(view, current, t, radius)}
        surface={surfaceAt(
          current === null ? undefined : view.phases[current],
          view.stations,
          t,
          radius,
          overlays,
        )}
        coastline={coast}
      />
    </section>
  );
}
