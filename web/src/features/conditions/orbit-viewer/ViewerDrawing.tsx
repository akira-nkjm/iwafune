import { type ReactNode, useCallback, useMemo } from "react";
import type { OrbitView, OrbitViewFrame } from "@/api/types";
import { useT } from "@/i18n";
import { Empty } from "@/kit/feedback/Empty";
import { inertialAxes } from "./axis-ends";
import type { TimeWindow } from "./drawn-span";
import { type Fit, fitKey } from "./fit";
import { GroundTrackMap } from "./GroundTrackMap";
import { coastSegments } from "./graticule";
import { HeliocentricDrawing } from "./HeliocentricDrawing";
import { InertialPlane } from "./InertialPlane";
import { LazySpaceView } from "./LazySpaceView";
import { footprintsAt, type OverlayOptions, surfaceAt } from "./overlay-model";
import { RotatingDrawing } from "./RotatingDrawing";
import type { FrameChoice, PlaneDim } from "./rotating-model";
import { useWindowedLayers } from "./use-windowed-layers";
import { scale3, sceneExtent, type Vec3 } from "./view-model";
import { phasePaths, pointAt, satelliteAt, sunAt, trackLayers } from "./viewer-data";

/** 図に出すものの選択 */
export interface ShownOptions extends OverlayOptions {
  /** 原点のまわりを回る天体の軌道（回転座標系。入れると図にも収める） */
  companion: boolean;
}

/** 描画の領域: 慣性系・回転座標系・日心（それぞれ平面か 3D）と地上軌跡。縦の flex の中で残りの高さを使う。描くフェーズが無ければ案内 */
export function Drawing({
  view,
  frame,
  choice,
  dim,
  enabled,
  current,
  t,
  radius,
  fit,
  within,
  shown,
  tools,
}: {
  view: OrbitView;
  frame: OrbitViewFrame;
  choice: FrameChoice | undefined;
  dim: PlaneDim;
  enabled: readonly number[];
  current: number | null;
  t: number;
  radius: number | null;
  /** 縮尺を合わせる相手 */
  fit: Fit;
  /** 時刻を動かす区間を濃く描く範囲（全体なら null） */
  within: TimeWindow | null;
  shown: ShownOptions;
  /** 図の右上の、視点の操作の帯の隣に置くもの */
  tools?: ReactNode;
}) {
  const m = useT().conditions.viewer;
  if (enabled.length === 0 || choice === undefined)
    return <Empty className="rounded-control border border-line">{m.nothingShown}</Empty>;
  const common = { view, enabled, current, t, within };
  if (choice.kind === "rotating") {
    const rotating = view.rotating_frames[choice.index];
    return rotating ? (
      <RotatingDrawing
        {...common}
        frame={rotating}
        dim={dim}
        fit={fit}
        companion={shown.companion}
        tools={tools}
      />
    ) : null;
  }
  if (choice.kind === "heliocentric")
    return <HeliocentricDrawing {...common} frame={frame} dim={dim} fit={fit} tools={tools} />;
  if (choice.kind === "ground_track") return <Track {...common} frame={frame} overlays={shown} />;
  if (dim === "plane")
    return (
      <div className="min-h-0 flex-1 overflow-hidden rounded-control border border-line">
        <InertialPlane {...common} frame={frame} fit={fit} tools={tools} />
      </div>
    );
  return radius === null ? null : (
    <Space {...common} frame={frame} radius={radius} fit={fit} overlays={shown} tools={tools} />
  );
}

function Track({
  view,
  frame,
  enabled,
  current,
  t,
  within,
  overlays,
}: {
  view: OrbitView;
  frame: OrbitViewFrame;
  enabled: readonly number[];
  current: number | null;
  t: number;
  within: TimeWindow | null;
  overlays: OverlayOptions;
}) {
  const showStations = overlays.stations;
  const { from, to } = within ?? { from: null, to: null };
  const layers = useMemo(
    () =>
      trackLayers(
        view,
        enabled,
        showStations,
        current,
        from === null || to === null ? null : { from, to },
      ),
    [view, enabled, showStations, current, from, to],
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
  fit,
  within,
  overlays,
  tools,
}: {
  view: OrbitView;
  frame: OrbitViewFrame;
  enabled: readonly number[];
  current: number | null;
  t: number;
  radius: number;
  fit: Fit;
  within: TimeWindow | null;
  overlays: OverlayOptions;
  tools?: ReactNode;
}) {
  const m = useT().conditions.viewer;
  const paths = useMemo(() => phasePaths(view, enabled), [view, enabled]);
  const scaled = useCallback((points: readonly Vec3[]) => scale3(points, 1 / radius), [radius]);
  const { drawn } = useWindowedLayers(paths, view.eclipses, scaled, current, within);
  const earth = frame.central === "earth";
  const coast = useMemo(
    () => (earth ? coastSegments(view.coastline_unit_sphere) : []),
    [earth, view.coastline_unit_sphere],
  );
  const extent = useMemo(
    () => sceneExtent(view, fit === "current" && current !== null ? [current] : enabled, radius),
    [view, enabled, radius, fit, current],
  );
  return (
    <section
      aria-label={m.scene}
      data-testid="orbit-3d"
      className="relative min-h-0 flex-1 overflow-hidden rounded-control border border-line"
    >
      <LazySpaceView
        layers={drawn}
        extent={extent}
        fit={fit}
        fitKey={fitKey(fit, current, enabled, view.phases)}
        tools={tools}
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
        axes={inertialAxes(m)}
      />
    </section>
  );
}
