import { ListTree, X } from "lucide-react";
import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import type { DesignView, OrbitView, OrbitViewFrame, OrbitViewRotatingFrame } from "@/api/types";
import { localized, useT } from "@/i18n";
import { cn } from "@/lib/cn";
import { Button } from "@/ui/button";
import { type DrawnSpan, defaultSpan, drawnSpans, drawnWindow, eclipseBands } from "./drawn-span";
import type { Fit } from "./fit";
import { PhaseList, UndatedManeuvers } from "./PhaseList";
import { RotatingNotes } from "./RotatingDrawing";
import { revolutionStarts } from "./revolutions";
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
  frameOfPhase,
  isHeliocentric,
  otherShadows,
  phaseTitle,
  reconcilePhases,
  shadowsAt,
  spanOf,
  togglePhase,
  viewableIndices,
} from "./view-model";
import { centralRadius } from "./viewer-data";

/** 時刻の読み出しを更新する間隔 [ms]（再生中。読み出しの整形は API を呼ぶので間引く） */
const READOUT_MS = 250;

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

/** 選んだ区間から決まる、描くフレーム・そのフレームの描く区間・時刻を動かす区間 */
function shownPhase(
  view: OrbitView,
  frames: readonly OrbitViewFrame[],
  enabled: readonly number[],
  selected: number | null,
) {
  const frame = frameOfPhase(view, frames, selected);
  const drawn = enabled.filter((i) => frame?.phases.includes(i));
  return { frame, drawn, current: currentPhase(drawn, selected) };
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
  span?: DrawnSpan;
  shown?: Partial<ShownOptions & { legend: boolean }>;
}

/**
 * 軌道のビューワー: 左の欄（フェーズの一覧と、この時刻の値）・図の見方の選択（1 段）・描画・時刻の操作。
 * 描く中心天体のフレームは、時刻を動かすフェーズで決まる。置き場所の高さに収め、一覧だけがスクロールする（図と時刻の操作は
 * いつも見える）。幅が狭いときは左の欄を畳み、ボタンで図の上に開く。
 * 状態（描くフェーズ・時刻を動かす区間・見方・図に出すもの・時刻）はここが持ち、描画は `Drawing`。
 */
export function FrameViewer({
  view,
  frames,
  design,
  initial,
}: {
  view: OrbitView;
  /** 見られるフレーム（1 つ以上） */
  frames: readonly OrbitViewFrame[];
  design: DesignView | undefined;
  initial?: ViewerInitial;
}) {
  const m = useT().conditions.viewer;
  const { close } = useT().common;
  const [enabled, setEnabled] = useState<number[]>(
    () => initial?.enabled ?? frames.flatMap((f) => viewableIndices(view, f)),
  );
  const [selected, setSelected] = useState<number | null>(initial?.selected ?? null);
  // 再取得で区間の並びが変わったら、添字ではなく区間の ID で描く区間と時刻を動かす区間を引き継ぐ
  const [seen, setSeen] = useState({ view, frames });
  if (seen.view.phases !== view.phases) {
    const before = shownPhase(seen.view, seen.frames, enabled, selected).current;
    const viewable = frames.flatMap((f) => viewableIndices(view, f));
    const next = reconcilePhases(seen.view.phases, view.phases, enabled, before, viewable);
    setSeen({ view, frames });
    setEnabled(next.enabled);
    setSelected(next.selected);
  }
  // 描く区間の並びは、時刻が進んでも同じ配列のまま渡す（図の線を作り直さないように）
  const { frame, drawn, current } = useMemo(
    () => shownPhase(view, frames, enabled, selected),
    [view, frames, enabled, selected],
  );
  const [picked, setPicked] = useState<FrameChoice | null>(null);
  const [pickedDim, setPickedDim] = useState<PlaneDim | null>(initial?.dim ?? null);
  const [fit, setFit] = useState<Fit>(initial?.fit ?? "current");
  const [shown, setShown] = useState({ ...SHOWN, ...initial?.shown });
  // 選んでいなければ（null）、または区間に無い長さなら、区間に合わせた初めの期間
  const [pickedSpan, setPickedSpan] = useState<DrawnSpan | null>(initial?.span ?? null);
  const [time, setTime] = useState(initial?.time ?? 0);
  const radius = frame ? centralRadius(view, frame) : null;
  const choices = useMemo(
    () => (frame ? frameChoices(view, frame, radius) : []),
    [view, frame, radius],
  );
  const same = (c: FrameChoice) =>
    picked?.kind === c.kind &&
    (c.kind !== "rotating" || (picked.kind === "rotating" && picked.index === c.index));
  const choice = choices.find(same) ?? initialChoice(choices, initial) ?? choices[0];
  // 初めは、慣性系は 3D、ほか（回転座標系と日心）は平面。選んだあとは、座標系を替えても選んだほうのまま
  const dim = pickedDim ?? (choice?.kind === "space" ? "3d" : "plane");
  const helio = frame !== undefined && isHeliocentric(frame);
  const track = choice?.kind === "ground_track";
  const rotatingFrame =
    choice?.kind === "rotating" ? view.rotating_frames[choice.index] : undefined;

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
  const spans = useMemo(() => drawnSpans(phase), [phase]);
  const drawnSpan = pickedSpan && spans.includes(pickedSpan) ? pickedSpan : defaultSpan(phase);
  const within = drawnWindow(drawnSpan, phase, t);
  const shadowBands = useMemo(() => {
    if (current === null) return [];
    const own = view.phases[current]?.central;
    return [false, true].flatMap((other) =>
      (["penumbra", "umbra"] as const)
        .map((kind) => ({
          other,
          kind,
          ranges: eclipseBands(
            view.eclipses,
            current,
            (e) => e.kind === kind && (e.caster !== own) === other,
            span,
          ),
        }))
        .filter((b) => b.ranges.length > 0),
    );
  }, [view, current, span]);
  const central = frame?.central;
  const others = useMemo(() => (central ? otherShadows(view, central) : []), [view, central]);
  const play = usePlayback({
    t,
    setT: setTime,
    span,
    repeats: phase?.path?.repeats ?? false,
    revolution,
  });
  const { setPlaying, setRate } = play;
  const readoutT = useSampled(t, READOUT_MS, play.playing);

  // 幅が狭いときの左の欄（幅があるときは、いつも出ている）
  const [panelOpen, setPanelOpen] = useState(false);
  const panel = useRef<HTMLElement>(null);
  const opener = useRef<HTMLButtonElement>(null);
  const panelId = useId();
  useEffect(() => {
    if (panelOpen) panel.current?.focus();
  }, [panelOpen]);
  const closePanel = () => {
    setPanelOpen(false);
    opener.current?.focus();
  };

  /** 時刻を動かす区間が変わったら、時刻を先頭に戻して止め、速さをその区間の初めの値に戻す */
  const changePhase = useCallback(
    (next: number[], pick: number | null, before: number | null) => {
      setEnabled(next);
      setSelected(pick);
      if (shownPhase(view, frames, next, pick).current !== before) {
        setTime(0);
        setPlaying(false);
        setRate(null);
      }
    },
    [view, frames, setPlaying, setRate],
  );
  const toggle = (i: number) => {
    const next = togglePhase(enabled, i, [i]);
    // 今のフレームを、描くフェーズをすべて外しても保つ
    changePhase(next, selected ?? current, current);
  };
  const pick = (i: number) => {
    changePhase(enabled.includes(i) ? enabled : togglePhase(enabled, i, [i]), i, current);
    if (panelOpen) closePanel();
  };

  return (
    <div className="relative grid min-h-0 min-w-0 flex-1 grid-rows-[minmax(0,1fr)] gap-4 min-[1100px]:grid-cols-[280px_minmax(0,1fr)]">
      <aside
        ref={panel}
        id={panelId}
        aria-label={m.phases}
        tabIndex={-1}
        onKeyDown={(e) => {
          if (panelOpen && e.key === "Escape") closePanel();
        }}
        className={cn(
          "min-h-0 min-w-0 flex-col gap-3 outline-none min-[1100px]:static min-[1100px]:flex min-[1100px]:w-auto min-[1100px]:border-0 min-[1100px]:p-0 min-[1100px]:shadow-none",
          panelOpen
            ? "absolute inset-y-0 left-0 z-20 flex w-[300px] max-w-full rounded-control border border-line bg-panel p-2 shadow-panel"
            : "hidden",
        )}
      >
        {/* 開いた欄は、開いたボタンに重なる */}
        <Button
          variant="ghost"
          size="icon-sm"
          title={close}
          aria-label={close}
          onClick={closePanel}
          className="self-end min-[1100px]:hidden"
        >
          <X size={14} aria-hidden />
        </Button>
        {/* スクロールする器は flex の中で縮むので、中身（枠）は縮めない */}
        <div className="min-h-0 flex-1 space-y-3 overflow-y-auto">
          <PhaseList
            view={view}
            frames={frames}
            frame={frame}
            enabled={enabled}
            current={current}
            design={design}
            onToggle={toggle}
            onPick={pick}
          />
          <UndatedManeuvers view={view} />
        </div>
        <section
          aria-label={m.readout.now}
          className="max-h-[50%] shrink-0 overflow-y-auto rounded-control border border-line px-3 py-2"
        >
          {phase && current !== null ? (
            <ViewerReadout
              title={phaseTitle(phase, m.phases)}
              phase={phase}
              stations={stationReadout}
              t={readoutT}
              shadows={helio ? undefined : shadowsAt(view, current, readoutT)}
              nameShadows={others.length > 0}
            />
          ) : (
            <p className="text-ink-3 text-xs">{m.time.none}</p>
          )}
        </section>
      </aside>
      <section className="flex min-h-0 min-w-0 flex-col gap-3 overflow-y-auto">
        <div className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-2">
          <Button
            ref={opener}
            variant="outline"
            size="sm"
            aria-expanded={panelOpen}
            aria-controls={panelId}
            onClick={() => setPanelOpen((open) => !open)}
            className="min-[1100px]:hidden"
          >
            <ListTree size={13} aria-hidden />
            {m.phases}
          </Button>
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
        {/* 図は残りの高さをすべて使う */}
        <div className="relative flex min-h-[160px] flex-1 flex-col">
          {frame && (
            <Drawing
              view={view}
              frame={frame}
              choice={choice}
              dim={dim}
              enabled={drawn}
              current={current}
              t={t}
              radius={radius}
              fit={fit}
              within={within}
              shown={shown}
              tools={!track && drawn.length > 1 && <FitChoice value={fit} onChange={setFit} />}
            />
          )}
          {shown.legend && central && drawn.length > 0 && (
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
                central={central}
                others={others}
              />
            </div>
          )}
        </div>
        <TimeControl
          t={t}
          span={span}
          step={sliderStep(span, revolution)}
          starts={revolutionStarts(phase)}
          onChange={setTime}
          playing={play.playing}
          onPlaying={play.setPlaying}
          rate={play.rate}
          onRate={play.setRate}
          drawn={{
            options: spans,
            value: drawnSpan,
            onChange: setPickedSpan,
            note: phase?.path?.repeats ? m.time.drawn.oneRevolution : undefined,
          }}
          bands={{ span, within, shadows: shadowBands }}
        />
        <div className="max-h-16 shrink-0 space-y-1 overflow-y-auto">
          {phase?.path?.repeats && <p className="text-ink-3 text-xs">{m.repeats}</p>}
          {drawn.map((i) => {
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
              enabled={drawn}
              phaseName={(i) => {
                const p = view.phases[i];
                return p ? phaseTitle(p, m.phases) : m.phases;
              }}
            />
          ) : (
            <p className="text-ink-3 text-xs">
              {caption(choice, dim, m, frame?.central === "earth")}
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
