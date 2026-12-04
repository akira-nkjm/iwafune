import { useCallback, useMemo, useState } from "react";
import type { CentralBody, DesignView, OrbitView, OrbitViewFrame } from "@/api/types";
import { localized, useT } from "@/i18n";
import { Empty } from "@/kit/feedback/Empty";
import { Segmented } from "@/kit/selection/Segmented";
import { GroundTrackMap } from "./GroundTrackMap";
import { LazySpaceView } from "./LazySpaceView";
import { PhaseList } from "./PhaseList";
import { TimeControl } from "./TimeControl";
import { usePlayback, useSampled } from "./use-playback";
import { ViewerLegend, ViewerReadout } from "./ViewerInfo";
import {
  currentPhase,
  type EarthView,
  earthViews,
  eclipseAt,
  hasHeliocentricFrame,
  phaseTitle,
  sceneExtent,
  spanOf,
  togglePhase,
  viewableIndices,
} from "./view-model";
import { centralRadius, pathLayers, pointAt, satelliteAt, sunAt, trackLayers } from "./viewer-data";

/** 時刻の読み出しを更新する間隔 [ms]（再生中。読み出しの整形は API を呼ぶので間引く） */
const READOUT_MS = 250;

/** 初めの状態（テストが描画を確かめるために指定する。省略すると、描ける区間をすべて描き、3D の時刻 0 から） */
export interface ViewerInitial {
  enabled?: number[];
  selected?: number | null;
  mode?: EarthView;
  time?: number;
}

/**
 * 1 つの中心天体のフレームのビューワー: フェーズの一覧（描く・時刻を動かす区間）・3D / 地上軌跡の切り替え・描画・時刻の操作・読み出し。
 * 状態（描くフェーズ・時刻を動かす区間・見方・時刻）はここが持ち、描画は `ViewerScene`（3D）と `GroundTrackMap`（2D）。
 */
export function FrameViewer({
  view,
  frame,
  frames,
  onFrame,
  design,
  initial,
}: {
  view: OrbitView;
  frame: OrbitViewFrame;
  frames: readonly OrbitViewFrame[];
  onFrame: (central: CentralBody) => void;
  design: DesignView | undefined;
  initial?: ViewerInitial;
}) {
  const m = useT().conditions.viewer;
  const radius = centralRadius(view, frame);
  const viewable = useMemo(() => viewableIndices(view, frame), [view, frame]);
  const [enabled, setEnabled] = useState<number[]>(initial?.enabled ?? viewable);
  const [selected, setSelected] = useState<number | null>(initial?.selected ?? null);
  const [mode, setMode] = useState<EarthView | null>(initial?.mode ?? null);
  const [time, setTime] = useState(initial?.time ?? 0);
  // 3D は中心天体の半径が分かるときだけ
  const modes = earthViews(frame).filter((v) => v !== "space" || radius !== null);
  const shown: EarthView | undefined = modes.find((v) => v === mode) ?? modes[0];

  const current = currentPhase(enabled, selected);
  const phase = current === null ? undefined : view.phases[current];
  const span = spanOf(phase);
  const t = Math.min(time, span);
  const play = usePlayback({ t, setT: setTime, span, repeats: phase?.path?.repeats ?? false });
  const { setPlaying } = play;
  const readoutT = useSampled(t, READOUT_MS, play.playing);

  /** 時刻を動かす区間が変わったら、時刻を先頭に戻して止める */
  const changePhase = useCallback(
    (next: number[], pick: number | null, before: number | null) => {
      setEnabled(next);
      setSelected(pick);
      if (currentPhase(next, pick) !== before) {
        setTime(0);
        setPlaying(false);
      }
    },
    [setPlaying],
  );
  const toggle = (i: number) => changePhase(togglePhase(enabled, i, viewable), selected, current);
  const pick = (i: number) =>
    changePhase(enabled.includes(i) ? enabled : togglePhase(enabled, i, viewable), i, current);

  return (
    <div className="grid min-w-0 gap-4 lg:grid-cols-[minmax(0,18rem)_minmax(0,1fr)]">
      <aside className="min-w-0 space-y-3">
        {frames.length > 1 && (
          <Segmented
            size="sm"
            label={m.frame}
            value={frame.central}
            options={frames.map((f) => ({
              value: f.central,
              label: localized(f.name.label, f.name.label_en),
            }))}
            onChange={onFrame}
          />
        )}
        <PhaseList
          view={view}
          indices={frame.phases}
          enabled={enabled}
          current={current}
          design={design}
          onToggle={toggle}
          onPick={pick}
        />
      </aside>
      <section className="flex min-w-0 flex-col gap-3">
        {modes.length > 1 && (
          <Segmented
            size="sm"
            label={m.views}
            value={shown ?? null}
            options={modes.map((v) => ({
              value: v,
              label: v === "space" ? m.view3d : m.viewTrack,
            }))}
            onChange={setMode}
          />
        )}
        <Drawing
          view={view}
          frame={frame}
          mode={shown}
          enabled={enabled}
          current={current}
          t={t}
          radius={radius}
        />
        <TimeControl
          t={t}
          span={span}
          onChange={setTime}
          playing={play.playing}
          onPlaying={play.setPlaying}
          speed={play.speed}
          onSpeed={play.setSpeed}
        />
        {phase && current !== null ? (
          <>
            <ViewerReadout
              title={phaseTitle(phase, m.phases)}
              phase={phase}
              t={readoutT}
              eclipse={eclipseAt(view.eclipses, current, readoutT)}
            />
            {phase.path?.repeats && <p className="text-ink-3 text-xs">{m.repeats}</p>}
          </>
        ) : (
          <p className="text-ink-3 text-xs">{m.time.none}</p>
        )}
        <ViewerLegend track={shown === "ground_track"} />
        <p className="text-ink-3 text-xs">
          {shown === "ground_track" ? m.captionTrack : m.caption3d}
        </p>
        {hasHeliocentricFrame(view) && <p className="text-ink-3 text-xs">{m.heliocentric}</p>}
      </section>
    </div>
  );
}

/** 描画の領域: 3D か地上軌跡。描くフェーズが無ければ案内 */
function Drawing({
  view,
  frame,
  mode,
  enabled,
  current,
  t,
  radius,
}: {
  view: OrbitView;
  frame: OrbitViewFrame;
  mode: EarthView | undefined;
  enabled: readonly number[];
  current: number | null;
  t: number;
  radius: number | null;
}) {
  const m = useT().conditions.viewer;
  if (enabled.length === 0 || mode === undefined)
    return <Empty className="rounded-control border border-line">{m.nothingShown}</Empty>;
  if (mode === "ground_track")
    return <Track view={view} frame={frame} enabled={enabled} current={current} t={t} />;
  return radius === null ? null : (
    <Space view={view} frame={frame} enabled={enabled} current={current} t={t} radius={radius} />
  );
}

function Track({
  view,
  frame,
  enabled,
  current,
  t,
}: {
  view: OrbitView;
  frame: OrbitViewFrame;
  enabled: readonly number[];
  current: number | null;
  t: number;
}) {
  const layers = useMemo(() => trackLayers(view, enabled), [view, enabled]);
  // 地上局は地球に固定した座標（緯度・経度）なので、地球まわりの図だけに出す
  const stations = frame.central === "earth" ? view.stations : [];
  return (
    <div className="overflow-hidden rounded-control border border-line">
      <GroundTrackMap
        layers={layers}
        stations={stations}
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
}: {
  view: OrbitView;
  frame: OrbitViewFrame;
  enabled: readonly number[];
  current: number | null;
  t: number;
  radius: number;
}) {
  const m = useT().conditions.viewer;
  const layers = useMemo(() => pathLayers(view, enabled, radius), [view, enabled, radius]);
  const extent = useMemo(() => sceneExtent(view, enabled, radius), [view, enabled, radius]);
  return (
    <section
      aria-label={m.scene}
      data-testid="orbit-3d"
      className="relative h-[min(60vh,560px)] min-h-[320px] overflow-hidden rounded-control border border-line"
    >
      <LazySpaceView
        layers={layers}
        extent={extent}
        sun={current === null ? null : sunAt(view, frame, current, t)}
        satellite={current === null ? null : satelliteAt(view, current, t, radius)}
      />
    </section>
  );
}
