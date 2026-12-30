import { MissingList } from "@/analysis/MissingList";
import type {
  CentralBody,
  DesignView,
  OrbitView,
  OrbitViewFrame,
  OrbitViewManeuver,
  OrbitViewPhase,
} from "@/api/types";
import { localized, useT } from "@/i18n";
import { Switch } from "@/kit/selection/Switch";
import { cn } from "@/lib/cn";
import { toneBg } from "@/lib/tone";
import { isViewable, phaseTitle, phaseTone, unviewableReason } from "./view-model";

/**
 * フェーズの一覧: 描くかどうかのスイッチ・色・名前（押すと時刻を動かすフェーズに選ぶ）・種類・周期・高度・期間（API の整形済みの文字列）。
 * 描けないフェーズは理由（不足入力と直し方・サンプルの失敗）を出し、スイッチは出さない。色は区間の添字から（`phaseTone`）。
 * 描けるフェーズには、そのフェーズに属するマヌーバ（名前と ΔV。API の整形済み）を挙げる（日付の無いマヌーバは印にならないため）。
 * ほかのフレーム（中心天体）のフェーズ（`elsewhere`）は、スイッチを出さず、どの表示にあるかを添えて、押すとそのフレームに切り替える。
 */
export function PhaseList({
  view,
  indices,
  elsewhere,
  enabled,
  current,
  design,
  onToggle,
  onPick,
  onFrame,
}: {
  view: OrbitView;
  /** 一覧に出す区間（`OrbitView::phases` の添字） */
  indices: readonly number[];
  /** ほかのフレームの区間（`OrbitView::phases` の添字 → そのフレーム。`indices` のうち、今のフレームでは描かないもの） */
  elsewhere?: ReadonlyMap<number, OrbitViewFrame>;
  enabled: readonly number[];
  /** 時刻を動かしている区間 */
  current: number | null;
  design: DesignView | undefined;
  onToggle: (index: number) => void;
  onPick: (index: number) => void;
  onFrame?: (central: CentralBody) => void;
}) {
  const m = useT().conditions.viewer;
  return (
    <ul aria-label={m.phases} className="flex flex-col gap-2">
      {indices.map((i) => {
        const phase = view.phases[i];
        if (!phase) return null;
        const other = elsewhere?.get(i);
        if (other)
          return (
            <ElsewhereRow
              key={i}
              phase={phase}
              index={i}
              frame={other}
              onFrame={() => onFrame?.(other.central)}
            />
          );
        return (
          <PhaseRow
            key={i}
            phase={phase}
            index={i}
            on={enabled.includes(i)}
            picked={current === i}
            design={design}
            onToggle={() => onToggle(i)}
            onPick={() => onPick(i)}
          />
        );
      })}
    </ul>
  );
}

/** ほかのフレームの区間: 名前・種類と、そのフレームの表示にある旨（押すと切り替える） */
function ElsewhereRow({
  phase,
  index,
  frame,
  onFrame,
}: {
  phase: OrbitViewPhase;
  index: number;
  frame: OrbitViewFrame;
  onFrame: () => void;
}) {
  const m = useT().conditions.viewer;
  const title = phaseTitle(phase, m.phases);
  const frameName = localized(frame.name.label, frame.name.label_en);
  return (
    <li
      data-testid="phase-elsewhere"
      className="min-w-0 rounded-control border border-line px-3 py-2 text-xs"
    >
      <div className="flex items-center gap-2">
        <span
          aria-hidden
          className={cn("size-3 shrink-0 rounded-full opacity-40", toneBg[phaseTone(index)])}
        />
        <span className="min-w-0 flex-1 truncate font-medium text-ink-2">{title}</span>
      </div>
      <p className="mt-1.5 text-ink-2">{m.kind[phase.kind]}</p>
      <button
        type="button"
        aria-label={m.helio.showFrame(frameName)}
        onClick={onFrame}
        className="mt-0.5 rounded-control text-left text-accent underline outline-none focus-visible:ring-2 focus-visible:ring-accent/40"
      >
        {m.helio.otherFrame(frameName)}
      </button>
    </li>
  );
}

function PhaseRow({
  phase,
  index,
  on,
  picked,
  design,
  onToggle,
  onPick,
}: {
  phase: OrbitViewPhase;
  index: number;
  on: boolean;
  picked: boolean;
  design: DesignView | undefined;
  onToggle: () => void;
  onPick: () => void;
}) {
  const m = useT().conditions.viewer;
  const title = phaseTitle(phase, m.phases);
  const viewable = isViewable(phase);
  return (
    <li
      className={cn(
        "min-w-0 rounded-control border px-3 py-2 text-xs",
        picked ? "border-accent bg-accent-tint" : "border-line",
      )}
    >
      <div className="flex items-center gap-2">
        <span
          aria-hidden
          className={cn(
            "size-3 shrink-0 rounded-full",
            toneBg[phaseTone(index)],
            !viewable && "opacity-40",
          )}
        />
        {viewable && <Switch value={on} onChange={onToggle} aria-label={m.phaseShow(title)} />}
        {viewable ? (
          <button
            type="button"
            aria-label={m.phasePick(title)}
            aria-pressed={picked}
            onClick={onPick}
            className="min-w-0 flex-1 truncate rounded-control text-left font-medium text-ink outline-none focus-visible:ring-2 focus-visible:ring-accent/40"
          >
            {title}
          </button>
        ) : (
          <span className="min-w-0 flex-1 truncate font-medium text-ink-2">{title}</span>
        )}
      </div>
      {viewable ? <PhaseFacts phase={phase} /> : <Unviewable phase={phase} design={design} />}
      {viewable && phase.missing.length > 0 && (
        <MissingList design={design} missing={phase.missing} />
      )}
      {viewable && <PhaseManeuvers phase={phase} />}
    </li>
  );
}

/** 種類・周期・高度・期間（API が整形した文字列をそのまま出す。無い項目は出さない） */
function PhaseFacts({ phase }: { phase: OrbitViewPhase }) {
  const m = useT().conditions.viewer;
  const rows: [string, string | undefined][] = [
    [m.period, phase.period?.display],
    [
      m.altitude,
      phase.altitude
        ? rangeText(phase.altitude.min.display, phase.altitude.max.display)
        : undefined,
    ],
    [m.duration, phase.duration?.display],
  ];
  return (
    <>
      <p className="mt-1.5 text-ink-2">{m.kind[phase.kind]}</p>
      <dl className="mt-0.5 grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-0.5 text-ink-3">
        {rows.map(([label, value]) =>
          value === undefined ? null : <FactRow key={label} label={label} value={value} />,
        )}
      </dl>
    </>
  );
}

/** フェーズに属するマヌーバ */
function PhaseManeuvers({ phase }: { phase: OrbitViewPhase }) {
  const m = useT().conditions.viewer;
  if (phase.maneuvers.length === 0) return null;
  return (
    <div className="mt-1.5" data-testid="phase-maneuvers">
      <ManeuverList label={m.maneuvers} maneuvers={phase.maneuvers} />
    </div>
  );
}

/** 日付が無く、どのフェーズの軌道にも使われていないマヌーバ（位置が決まらず図に描けないので、一覧の下に挙げる）。無ければ何も出さない */
export function UndatedManeuvers({ view }: { view: OrbitView }) {
  const m = useT().conditions.viewer;
  if (view.undated_maneuvers.length === 0) return null;
  return (
    <div data-testid="undated-maneuvers" className="min-w-0 px-3 text-xs">
      <p className="mb-1 text-ink-3">{m.undated}</p>
      <ManeuverList label={m.undated} maneuvers={view.undated_maneuvers} />
    </div>
  );
}

/** マヌーバの名前と ΔV（ΔV は API の整形済みの文字列。無ければ名前だけ） */
function ManeuverList({
  label,
  maneuvers,
}: {
  label: string;
  maneuvers: readonly OrbitViewManeuver[];
}) {
  const m = useT().conditions.viewer;
  return (
    <ul aria-label={label} className="space-y-0.5 text-ink-3">
      {maneuvers.map((x) => (
        <li key={x.id} className="flex min-w-0 justify-between gap-3">
          <span className="min-w-0 truncate text-ink-2">{x.name}</span>
          {x.delta_v && (
            <span className="num shrink-0">
              {m.deltaV} {x.delta_v.display}
            </span>
          )}
        </li>
      ))}
    </ul>
  );
}

/** 最小と最大の表示が同じ（円軌道など）なら 1 つだけ出す。 */
function rangeText(min: string, max: string): string {
  return min === max ? min : `${min} – ${max}`;
}

function FactRow({ label, value }: { label: string; value: string }) {
  return (
    <>
      <dt>{label}</dt>
      <dd className="num min-w-0 text-ink-2">{value}</dd>
    </>
  );
}

/** 描けない理由: 不足入力は既存の不足入力の表示（直し方つき）、サンプルを取れなかったときはその理由 */
function Unviewable({ phase, design }: { phase: OrbitViewPhase; design: DesignView | undefined }) {
  const m = useT().conditions.viewer;
  const reason = unviewableReason(phase);
  return (
    <div className="mt-1.5 space-y-1.5">
      <p className="text-ink-3">{reason === "missing" ? m.noOrbit : m.noSamples}</p>
      {reason === "error" && phase.error && <p className="text-ink-2">{phase.error}</p>}
      <MissingList design={design} missing={phase.missing} />
    </div>
  );
}
