import { Fragment } from "react";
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

/** 一覧の枠（フェーズと、日付の無いマヌーバで同じ見た目にする） */
const frameClass = "min-w-0 overflow-hidden rounded-control border border-line text-xs";

/** 行に出す値（左からの並び） */
const FACTS = ["altitude", "period", "duration"] as const;
type Fact = (typeof FACTS)[number];

/** 値の列の幅。高度は範囲になることがあるので広く取る */
const FACT_WIDTH: Record<Fact, string> = {
  altitude: "minmax(0,1.3fr)",
  period: "minmax(0,1fr)",
  duration: "minmax(0,1fr)",
};

/** 出す列だけの幅の並び（項目名の行とフェーズの行で同じものを使って揃える） */
function factGrid(columns: readonly Fact[]) {
  return { gridTemplateColumns: columns.map((f) => FACT_WIDTH[f]).join(" ") };
}

/** 項目名 */
function factLabel(fact: Fact, m: ReturnType<typeof useT>["conditions"]["viewer"]): string {
  return { altitude: m.altitude, period: m.period, duration: m.duration }[fact];
}

/** 値の表示（API が整形した文字列をそのまま使う）。範囲なら最小と最大の 2 つ、最小と最大の表示が同じ（円軌道など）なら 1 つ、無ければ空 */
function factTexts(phase: OrbitViewPhase, fact: Fact): string[] {
  if (fact === "altitude") {
    if (!phase.altitude) return [];
    const { min, max } = phase.altitude;
    return min.display === max.display ? [min.display] : [`${min.display} –`, max.display];
  }
  const value = phase[fact];
  return value ? [value.display] : [];
}

/**
 * フェーズの一覧: 1 つの枠の中に 1 フェーズ 1 行で、色・名前・描くかどうかのスイッチと、高度・周期・期間（API の整形済みの文字列）を出す。
 * 項目名は上に 1 回だけ出し、値の列を揃えて見比べられるようにする。行のどこを押しても、時刻を動かすフェーズに選ぶ。
 * 種類は、一覧の中で 1 つだけなら見出しに、違うものがあれば行ごとに出す。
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
  const listed = indices.flatMap((i) => view.phases[i] ?? []);
  const kinds = new Set(listed.map((p) => p.kind));
  const sameKind = kinds.size === 1 ? listed[0]?.kind : undefined;
  const drawn = indices.flatMap((i) => {
    const phase = view.phases[i];
    return phase && isViewable(phase) && !elsewhere?.has(i) ? [phase] : [];
  });
  const columns = FACTS.filter((f) => drawn.some((p) => factTexts(p, f).length > 0));
  return (
    <div className={frameClass}>
      <div className="border-line border-b px-3 py-2">
        <p className="flex items-baseline justify-between gap-3">
          <span className="font-medium text-ink-2">{m.phases}</span>
          {sameKind && <span className="text-ink-3">{m.kind[sameKind]}</span>}
        </p>
        {columns.length > 0 && (
          <div aria-hidden style={factGrid(columns)} className="mt-1 grid gap-x-2 text-ink-3">
            {columns.map((f) => (
              <span key={f}>{factLabel(f, m)}</span>
            ))}
          </div>
        )}
      </div>
      <ul aria-label={m.phases} className="divide-y divide-line">
        {indices.map((i) => {
          const phase = view.phases[i];
          if (!phase) return null;
          const kind = sameKind ? undefined : m.kind[phase.kind];
          const other = elsewhere?.get(i);
          if (other)
            return (
              <ElsewhereRow
                key={i}
                phase={phase}
                index={i}
                kind={kind}
                frame={other}
                onFrame={() => onFrame?.(other.central)}
              />
            );
          return (
            <PhaseRow
              key={i}
              phase={phase}
              index={i}
              kind={kind}
              columns={columns}
              on={enabled.includes(i)}
              picked={current === i}
              design={design}
              onToggle={() => onToggle(i)}
              onPick={() => onPick(i)}
            />
          );
        })}
      </ul>
    </div>
  );
}

/** ほかのフレームの区間: 名前・種類と、そのフレームの表示にある旨（押すと切り替える） */
function ElsewhereRow({
  phase,
  index,
  kind,
  frame,
  onFrame,
}: {
  phase: OrbitViewPhase;
  index: number;
  kind: string | undefined;
  frame: OrbitViewFrame;
  onFrame: () => void;
}) {
  const m = useT().conditions.viewer;
  const title = phaseTitle(phase, m.phases);
  const frameName = localized(frame.name.label, frame.name.label_en);
  return (
    <li data-testid="phase-elsewhere" className="min-w-0 px-3 py-2">
      <div className="flex items-center gap-2">
        <span
          aria-hidden
          className={cn("size-3 shrink-0 rounded-full opacity-40", toneBg[phaseTone(index)])}
        />
        <span className="min-w-0 flex-1 break-words font-medium text-ink-2">{title}</span>
      </div>
      {kind && <p className="mt-1 text-ink-3">{kind}</p>}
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
  kind,
  columns,
  on,
  picked,
  design,
  onToggle,
  onPick,
}: {
  phase: OrbitViewPhase;
  index: number;
  kind: string | undefined;
  columns: readonly Fact[];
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
        "relative min-w-0 px-3 py-2",
        picked ? "bg-accent-tint" : viewable && "hover:bg-panel-2",
      )}
    >
      <div className="flex items-center gap-2">
        <span
          aria-hidden
          className={cn(
            "size-3 shrink-0 rounded-full",
            toneBg[phaseTone(index)],
            !(viewable && on) && "opacity-40",
          )}
        />
        {viewable ? (
          // 押せる範囲は `after` で行全体に広げる。行の中のほかの操作（スイッチ・不足入力のリンクとボタン）は `z-10` で上に出す
          <button
            type="button"
            aria-label={m.phasePick(title)}
            aria-pressed={picked}
            onClick={onPick}
            className="min-w-0 flex-1 cursor-pointer break-words text-left font-medium text-ink outline-none after:absolute after:inset-0 focus-visible:after:ring-2 focus-visible:after:ring-accent/40 focus-visible:after:ring-inset"
          >
            {title}
          </button>
        ) : (
          <span className="min-w-0 flex-1 break-words font-medium text-ink-2">{title}</span>
        )}
        {viewable && (
          <Switch value={on} onChange={onToggle} aria-label={m.phaseShow(title)} className="z-10" />
        )}
      </div>
      {kind && <p className="mt-1 text-ink-3">{kind}</p>}
      {viewable ? (
        <PhaseFacts phase={phase} columns={columns} />
      ) : (
        <Unviewable phase={phase} design={design} />
      )}
      {viewable && phase.missing.length > 0 && (
        // 余白や文字を押すと行が選ばれ、中のリンクと直し方のボタンはそのまま押せる
        <div className="pointer-events-none relative z-10 mt-1.5 [&_a]:pointer-events-auto [&_button]:pointer-events-auto">
          <MissingList design={design} missing={phase.missing} />
        </div>
      )}
      {viewable && <PhaseManeuvers phase={phase} />}
    </li>
  );
}

/** 高度・周期・期間（項目名は一覧の上にあるので、行では読み上げにだけ出す。無い値は「—」） */
function PhaseFacts({ phase, columns }: { phase: OrbitViewPhase; columns: readonly Fact[] }) {
  const m = useT().conditions.viewer;
  if (columns.length === 0) return null;
  return (
    <dl style={factGrid(columns)} className="mt-1 grid gap-x-2 text-ink-2">
      {columns.map((f) => (
        <div key={f} className="min-w-0">
          <dt className="sr-only">{factLabel(f, m)}</dt>
          <dd className="num">
            <FactValue texts={factTexts(phase, f)} />
          </dd>
        </div>
      ))}
    </dl>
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
    <div data-testid="undated-maneuvers" className={frameClass}>
      <p className="border-line border-b px-3 py-2 font-medium text-ink-2">{m.undated}</p>
      <div className="px-3 py-2">
        <ManeuverList label={m.undated} maneuvers={view.undated_maneuvers} />
      </div>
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
    <ul aria-label={label} className="space-y-1 text-ink-3">
      {maneuvers.map((x) => (
        <li key={x.id} className="flex min-w-0 justify-between gap-3">
          <span className="min-w-0 break-words text-ink-2">{x.name}</span>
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

/** 値。範囲は、数値と単位の間では折り返さず、最小と最大の間でだけ折り返す */
function FactValue({ texts }: { texts: readonly string[] }) {
  if (texts.length === 0) return "—";
  return texts.map((text, i) => (
    <Fragment key={text}>
      {i > 0 && " "}
      <span className="whitespace-nowrap">{text}</span>
    </Fragment>
  ));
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
