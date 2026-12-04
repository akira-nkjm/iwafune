import { MissingList } from "@/analysis/MissingList";
import type { DesignView, OrbitView, OrbitViewPhase } from "@/api/types";
import { useT } from "@/i18n";
import { Switch } from "@/kit/selection/Switch";
import { cn } from "@/lib/cn";
import { toneBg } from "@/lib/tone";
import { isViewable, phaseTitle, phaseTone, unviewableReason } from "./view-model";

/**
 * フェーズの一覧: 描くかどうかのスイッチ・色・名前（押すと時刻を動かすフェーズに選ぶ）・種類・周期・高度・期間（API の整形済みの文字列）。
 * 描けないフェーズは理由（不足入力と直し方・サンプルの失敗）を出し、スイッチは出さない。色は区間の添字から（`phaseTone`）。
 */
export function PhaseList({
  view,
  indices,
  enabled,
  current,
  design,
  onToggle,
  onPick,
}: {
  view: OrbitView;
  /** 一覧に出す区間（`OrbitView::phases` の添字） */
  indices: readonly number[];
  enabled: readonly number[];
  /** 時刻を動かしている区間 */
  current: number | null;
  design: DesignView | undefined;
  onToggle: (index: number) => void;
  onPick: (index: number) => void;
}) {
  const m = useT().conditions.viewer;
  return (
    <ul aria-label={m.phases} className="flex flex-col gap-2">
      {indices.map((i) => {
        const phase = view.phases[i];
        if (!phase) return null;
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
