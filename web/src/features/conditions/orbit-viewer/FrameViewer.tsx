import { useCallback, useMemo, useState } from "react";
import type {
  CentralBody,
  DesignView,
  OrbitView,
  OrbitViewFrame,
  OrbitViewRotatingFrame,
} from "@/api/types";
import { localized, useT } from "@/i18n";
import { Segmented } from "@/kit/selection/Segmented";
import { Switch } from "@/kit/selection/Switch";
import { PhaseList, UndatedManeuvers } from "./PhaseList";
import { RotatingNotes } from "./RotatingDrawing";
import { type PlaneDim, partnerOf, rotatingFramesOf, type ViewMode } from "./rotating-model";
import { TimeControl } from "./TimeControl";
import { sliderStep, usePlayback, useSampled } from "./use-playback";
import { Drawing, HelioControls, modeLabel, RotatingControls } from "./ViewerDrawing";
import { ViewerLegend, ViewerReadout } from "./ViewerInfo";
import {
  currentPhase,
  earthViews,
  eclipseAt,
  isHeliocentric,
  phaseTitle,
  reconcilePhases,
  spanOf,
  togglePhase,
  unframedIndices,
  viewableIndices,
} from "./view-model";
import { centralRadius } from "./viewer-data";

/** 時刻の読み出しを更新する間隔 [ms]（再生中。読み出しの整形は API を呼ぶので間引く） */
const READOUT_MS = 250;

/** ほかのフレームの区間（`phases` の添字 → そのフレーム） */
function otherFramePhases(
  frames: readonly OrbitViewFrame[],
  frame: OrbitViewFrame,
): Map<number, OrbitViewFrame> {
  const out = new Map<number, OrbitViewFrame>();
  for (const f of frames) {
    if (f.central === frame.central) continue;
    for (const i of f.phases) out.set(i, f);
  }
  return out;
}

/** 組のもう一方の天体の表示名（凡例の「…の向き」に使う） */
function partnerName(rf: OrbitViewRotatingFrame): string | undefined {
  const n = partnerOf(rf)?.name;
  return n ? localized(n.label, n.label_en) : undefined;
}

/** 初めの状態（テストが描画を確かめるために指定する。省略すると、描ける区間をすべて描き、3D の時刻 0 から） */
export interface ViewerInitial {
  enabled?: number[];
  selected?: number | null;
  mode?: ViewMode;
  /** 回転座標系の見方のとき、どの座標系か（`OrbitView::rotating_frames` の添字）と、描き方 */
  rotatingFrame?: number;
  /** 平面の図（回転座標系・日心）の描き方 */
  planeDim?: PlaneDim;
  time?: number;
  footprint?: boolean;
}

/**
 * 1 つの中心天体のフレームのビューワー: フェーズの一覧（描く・時刻を動かす区間）・3D / 地上軌跡の切り替え・描画・時刻の操作・読み出し。
 * 幅があるときは置き場所の高さに収め、一覧と読み出しだけがそれぞれの中でスクロールする（図と時刻の操作はいつも見える）。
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
  // 再取得で区間の並びが変わったら、添字ではなく区間の ID で描く区間と時刻を動かす区間を引き継ぐ
  const [seenPhases, setSeenPhases] = useState(view.phases);
  if (seenPhases !== view.phases) {
    const next = reconcilePhases(seenPhases, view.phases, enabled, selected, viewable);
    setSeenPhases(view.phases);
    setEnabled(next.enabled);
    setSelected(next.selected);
  }
  const [mode, setMode] = useState<ViewMode | null>(initial?.mode ?? null);
  const [rotatingPick, setRotatingPick] = useState<number | null>(initial?.rotatingFrame ?? null);
  const [planeDim, setPlaneDim] = useState<PlaneDim>(initial?.planeDim ?? "plane");
  const [showStations, setShowStations] = useState(true);
  const [showFootprint, setShowFootprint] = useState(initial?.footprint ?? false);
  const [time, setTime] = useState(initial?.time ?? 0);
  // 3D は中心天体の半径が分かるときだけ。回転座標系は API が出した座標系があるときだけ
  const rotating = useMemo(() => rotatingFramesOf(view, frame), [view, frame]);
  // 太陽が中心のフレームは、黄道面（と 3D）の日心の見方だけ
  const helio = isHeliocentric(frame);
  const modes: ViewMode[] = helio
    ? ["heliocentric"]
    : [
        ...earthViews(frame).filter((v) => v !== "space" || radius !== null),
        ...(rotating.length > 0 ? (["rotating"] as const) : []),
      ];
  const shown: ViewMode | undefined = modes.find((v) => v === mode) ?? modes[0];
  const rotatingIndex =
    rotatingPick !== null && rotating.includes(rotatingPick) ? rotatingPick : rotating[0];
  const rotatingFrame =
    rotatingIndex === undefined ? undefined : view.rotating_frames[rotatingIndex];

  // フレームが複数あるとき、ほかのフレームの区間も一覧に出す（描けないので、どのフレームの表示にあるかを添える）
  const elsewhere = useMemo(() => otherFramePhases(frames, frame), [frames, frame]);
  // どのフレームにも入らない区間（サンプルを取れなかったもの）も、不足入力と失敗の理由を見せるために出す
  const listed = useMemo(
    () =>
      [...frame.phases, ...elsewhere.keys(), ...unframedIndices(view, frames)].sort(
        (a, b) => a - b,
      ),
    [view, frame, frames, elsewhere],
  );

  const current = currentPhase(enabled, selected);
  const phase = current === null ? undefined : view.phases[current];
  const stationReadout = phase?.earth_overlay && view.stations.length > 0 ? view.stations : [];
  const showOverlayControls =
    stationReadout.length > 0 && (shown === "space" || shown === "ground_track");
  const span = spanOf(phase);
  const t = Math.min(time, span);
  const revolution = phase?.path?.revolution_s ?? null;
  const play = usePlayback({
    t,
    setT: setTime,
    span,
    repeats: phase?.path?.repeats ?? false,
    revolution,
  });
  const { setPlaying, setRate } = play;
  const readoutT = useSampled(t, READOUT_MS, play.playing);

  /** 時刻を動かす区間が変わったら、時刻を先頭に戻して止め、速さをその区間の初めの値に戻す */
  const changePhase = useCallback(
    (next: number[], pick: number | null, before: number | null) => {
      setEnabled(next);
      setSelected(pick);
      if (currentPhase(next, pick) !== before) {
        setTime(0);
        setPlaying(false);
        setRate(null);
      }
    },
    [setPlaying, setRate],
  );
  const toggle = (i: number) => changePhase(togglePhase(enabled, i, viewable), selected, current);
  const pick = (i: number) =>
    changePhase(enabled.includes(i) ? enabled : togglePhase(enabled, i, viewable), i, current);

  return (
    <div className="grid min-w-0 gap-4 lg:min-h-0 lg:flex-1 lg:grid-cols-[minmax(0,18rem)_minmax(0,1fr)] lg:grid-rows-[minmax(0,1fr)]">
      <aside className="min-w-0 space-y-3 lg:overflow-y-auto">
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
          indices={listed}
          elsewhere={elsewhere}
          enabled={enabled}
          current={current}
          design={design}
          onToggle={toggle}
          onPick={pick}
          onFrame={onFrame}
        />
        <UndatedManeuvers view={view} />
      </aside>
      <section className="flex min-w-0 flex-col gap-3 lg:min-h-0 lg:overflow-y-auto">
        <div className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-2">
          {modes.length > 1 && (
            <Segmented
              size="sm"
              label={m.views}
              value={shown ?? null}
              options={modes.map((v) => ({
                value: v,
                label: modeLabel(v, m),
              }))}
              onChange={setMode}
            />
          )}
          {shown === "rotating" && rotatingFrame && (
            <RotatingControls
              view={view}
              indices={rotating}
              selected={rotatingIndex}
              onPick={setRotatingPick}
              dim={planeDim}
              onDim={setPlaneDim}
            />
          )}
          {shown === "heliocentric" && <HelioControls dim={planeDim} onDim={setPlaneDim} />}
          {showOverlayControls && (
            <div className="flex flex-wrap gap-4">
              <Switch
                value={showStations}
                onChange={setShowStations}
                aria-label={m.overlays.stations}
              >
                {m.overlays.stations}
              </Switch>
              {phase?.earth_overlay?.footprints.length ? (
                <Switch
                  value={showFootprint}
                  onChange={setShowFootprint}
                  aria-label={m.overlays.footprint}
                >
                  {m.overlays.footprint}
                </Switch>
              ) : null}
            </div>
          )}
        </div>
        {/* 図は残りの高さをすべて使う（幅が狭くてページをスクロールさせるときは、窓の高さの割合） */}
        <div className="flex h-[60vh] min-h-[160px] flex-col lg:h-auto lg:flex-1">
          <Drawing
            view={view}
            frame={frame}
            mode={shown}
            enabled={enabled}
            current={current}
            t={t}
            radius={radius}
            rotating={rotatingFrame}
            planeDim={planeDim}
            overlays={{ stations: showStations, footprint: showFootprint }}
          />
        </div>
        <TimeControl
          t={t}
          span={span}
          step={sliderStep(span, revolution)}
          onChange={setTime}
          playing={play.playing}
          onPlaying={play.setPlaying}
          rate={play.rate}
          onRate={play.setRate}
        />
        {/* 再生中に行の数が変わっても図の大きさが変わらないよう、高さを決めてこの中だけをスクロールする */}
        <div className="shrink-0 space-y-2 lg:h-32 lg:overflow-y-auto">
          {phase && current !== null ? (
            <>
              <ViewerReadout
                title={phaseTitle(phase, m.phases)}
                phase={phase}
                stations={stationReadout}
                t={readoutT}
                eclipse={helio ? undefined : eclipseAt(view.eclipses, current, readoutT)}
              />
              {phase.path?.repeats && <p className="text-ink-3 text-xs">{m.repeats}</p>}
            </>
          ) : (
            <p className="text-ink-3 text-xs">{m.time.none}</p>
          )}
          {enabled.map((i) => {
            const p = view.phases[i];
            return p?.path?.coarse_turn ? (
              <p key={i} className="text-ink-3 text-xs" data-testid="viewer-coarse">
                {m.coarse(phaseTitle(p, m.phases), p.path.coarse_turn.display)}
              </p>
            ) : null;
          })}
          <ViewerLegend
            track={shown === "ground_track"}
            helio={shown === "heliocentric"}
            stations={showOverlayControls && showStations ? stationReadout : []}
            footprint={showOverlayControls && showFootprint}
            partner={shown === "rotating" && rotatingFrame ? partnerName(rotatingFrame) : undefined}
          />
          {shown === "rotating" && rotatingFrame ? (
            <RotatingNotes
              frame={rotatingFrame}
              enabled={enabled}
              phaseName={(i) => {
                const p = view.phases[i];
                return p ? phaseTitle(p, m.phases) : m.phases;
              }}
            />
          ) : (
            <p className="text-ink-3 text-xs">{caption(shown, m, frame.central === "earth")}</p>
          )}
        </div>
      </section>
    </div>
  );
}

/** 見方ごとの説明（回転座標系は `RotatingNotes`） */
function caption(
  mode: ViewMode | undefined,
  m: { caption3d: string; captionTrack: string; helio: { caption: string } },
  earth: boolean,
): string | null {
  if (mode === "heliocentric") return m.helio.caption;
  if (!earth) return null;
  return mode === "ground_track" ? m.captionTrack : m.caption3d;
}
