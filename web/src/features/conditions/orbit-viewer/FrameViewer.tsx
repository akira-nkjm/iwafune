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
import { cn } from "@/lib/cn";
import type { Fit } from "./fit";
import { PhaseList, UndatedManeuvers } from "./PhaseList";
import { RotatingNotes } from "./RotatingDrawing";
import {
  companionsOf,
  type FrameChoice,
  type PlaneDim,
  partnerOf,
  rotatingFramesOf,
} from "./rotating-model";
import { TimeControl } from "./TimeControl";
import { sliderStep, usePlayback, useSampled } from "./use-playback";
import { FitChoice, FrameChoices, type ShownItem, ShownMenu } from "./ViewerChoices";
import { Drawing, type ShownOptions } from "./ViewerDrawing";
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

/** 図に出すものの初めの選択 */
const SHOWN = { stations: true, footprint: false, companion: false, legend: true };

/** フレームで選べる座標系: 慣性系（中心天体の半径が分かるとき）・API が出した回転座標系・地上軌跡。太陽が中心なら日心だけ */
function frameChoices(
  view: OrbitView,
  frame: OrbitViewFrame,
  radius: number | null,
): FrameChoice[] {
  if (isHeliocentric(frame)) return [{ kind: "heliocentric" }];
  const views = earthViews(frame);
  return [
    ...(views.includes("space") && radius !== null ? [{ kind: "space" } as const] : []),
    ...rotatingFramesOf(view, frame).map((index) => ({ kind: "rotating", index }) as const),
    ...(views.includes("ground_track") ? [{ kind: "ground_track" } as const] : []),
  ];
}

function initialChoice(
  choices: readonly FrameChoice[],
  initial: ViewerInitial | undefined,
): FrameChoice | undefined {
  return choices.find(
    (c) =>
      c.kind === initial?.mode &&
      (c.kind !== "rotating" ||
        initial.rotatingFrame === undefined ||
        c.index === initial.rotatingFrame),
  );
}

/** 初めの状態（テストが描画を確かめるために指定する。省略すると、描ける区間をすべて描き、3D の時刻 0 から） */
export interface ViewerInitial {
  enabled?: number[];
  selected?: number | null;
  /** 座標系（`rotating` は `rotatingFrame` 番目。既定は先頭） */
  mode?: FrameChoice["kind"];
  /** `OrbitView::rotating_frames` の添字 */
  rotatingFrame?: number;
  /** 平面か 3D か（既定は座標系で決まる） */
  dim?: PlaneDim;
  fit?: Fit;
  time?: number;
  shown?: Partial<ShownOptions & { legend: boolean }>;
}

/**
 * 1 つの中心天体のフレームのビューワー: フェーズの一覧（描く・時刻を動かす区間）・図の見方の選択（1 段）・描画・時刻の操作・読み出し。
 * 幅があるときは置き場所の高さに収め、一覧と読み出しだけがそれぞれの中でスクロールする（図と時刻の操作はいつも見える）。
 * 状態（描くフェーズ・時刻を動かす区間・見方・図に出すもの・時刻）はここが持ち、描画は `Drawing`。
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
  const [picked, setPicked] = useState<FrameChoice | null>(null);
  const [pickedDim, setPickedDim] = useState<PlaneDim | null>(initial?.dim ?? null);
  const [fit, setFit] = useState<Fit>(initial?.fit ?? "current");
  const [shown, setShown] = useState({ ...SHOWN, ...initial?.shown });
  const [time, setTime] = useState(initial?.time ?? 0);
  const choices = useMemo(() => frameChoices(view, frame, radius), [view, frame, radius]);
  const same = (c: FrameChoice) =>
    picked?.kind === c.kind &&
    (c.kind !== "rotating" || (picked.kind === "rotating" && picked.index === c.index));
  const choice = choices.find(same) ?? initialChoice(choices, initial) ?? choices[0];
  // 初めは、慣性系は 3D、ほか（回転座標系と日心）は平面。選んだあとは、座標系を替えても選んだほうのまま
  const dim = pickedDim ?? (choice?.kind === "space" ? "3d" : "plane");
  const helio = isHeliocentric(frame);
  const track = choice?.kind === "ground_track";
  const rotatingFrame =
    choice?.kind === "rotating" ? view.rotating_frames[choice.index] : undefined;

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
  // 地上局と可視は、地球の表面を描く図（慣性系の 3D と地上軌跡）だけに出す
  const surface =
    stationReadout.length > 0 && (track || (choice?.kind === "space" && dim === "3d"));
  const show = (key: keyof typeof SHOWN) => ({
    key,
    value: shown[key],
    onChange: (value: boolean) => setShown((old) => ({ ...old, [key]: value })),
  });
  const companions = rotatingFrame ? companionsOf(rotatingFrame) : [];
  const items: ShownItem[] = [
    ...(surface ? [{ ...show("stations"), label: m.overlays.stations }] : []),
    ...(surface && phase?.earth_overlay?.footprints.length
      ? [{ ...show("footprint"), label: m.overlays.footprint }]
      : []),
    ...(companions.length > 0
      ? [
          {
            ...show("companion"),
            label: m.overlays.companion(
              companions.map((b) => localized(b.name.label, b.name.label_en)).join(", "),
            ),
          },
        ]
      : []),
    { ...show("legend"), label: m.overlays.legend },
  ];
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
          <FrameChoices
            view={view}
            choices={choices}
            value={choice}
            onChange={setPicked}
            dim={dim}
            onDim={setPickedDim}
          />
          <div className="ml-auto">
            <ShownMenu items={items} />
          </div>
        </div>
        {/* 図は残りの高さをすべて使う（幅が狭くてページをスクロールさせるときは、窓の高さの割合） */}
        <div className="relative flex h-[60vh] min-h-[160px] flex-col lg:h-auto lg:flex-1">
          <Drawing
            view={view}
            frame={frame}
            choice={choice}
            dim={dim}
            enabled={enabled}
            current={current}
            t={t}
            radius={radius}
            fit={fit}
            shown={shown}
            tools={!track && enabled.length > 1 && <FitChoice value={fit} onChange={setFit} />}
          />
          {shown.legend && enabled.length > 0 && (
            <div
              className={cn(
                "pointer-events-none absolute max-w-[60%] rounded-control bg-panel/80 px-2 py-1",
                // 平面と地図では、軸の目盛りの内側に置く
                !track && dim === "3d" ? "bottom-2 left-2" : "bottom-11 left-[84px]",
              )}
            >
              <ViewerLegend
                track={track}
                helio={choice?.kind === "heliocentric"}
                stations={surface && shown.stations ? stationReadout : []}
                footprint={surface && shown.footprint}
                partner={rotatingFrame ? partnerName(rotatingFrame) : undefined}
              />
            </div>
          )}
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
          {rotatingFrame ? (
            <RotatingNotes
              frame={rotatingFrame}
              enabled={enabled}
              phaseName={(i) => {
                const p = view.phases[i];
                return p ? phaseTitle(p, m.phases) : m.phases;
              }}
            />
          ) : (
            <p className="text-ink-3 text-xs">
              {caption(choice, dim, m, frame.central === "earth")}
            </p>
          )}
        </div>
      </section>
    </div>
  );
}

/** 見方ごとの説明（回転座標系は `RotatingNotes`） */
function caption(
  choice: FrameChoice | undefined,
  dim: PlaneDim,
  m: ReturnType<typeof useT>["conditions"]["viewer"],
  earth: boolean,
): string | null {
  if (choice?.kind === "heliocentric") return m.helio.caption;
  if (choice?.kind === "space" && dim === "plane") return m.inertial.caption;
  if (!earth) return null;
  return choice?.kind === "ground_track" ? m.captionTrack : m.caption3d;
}
