import type { OrbitViewEclipseKind, OrbitViewPhase } from "@/api/types";
import { useT } from "@/i18n";
import { cn } from "@/lib/cn";
import { Formatted } from "@/quantity/Formatted";

/**
 * 時刻の読み出し: フェーズ・フェーズの始めからの経過（API の整形）・フェーズの始めの日（API の ISO 8601）・蝕の中か。
 * 経過は `Formatted`（単位と桁はサーバーが選ぶ）。日はフェーズの始めの日をそのまま出す（時刻ごとの日付は API が持たない）。
 */
export function ViewerReadout({
  title,
  phase,
  t,
  eclipse,
}: {
  title: string;
  phase: OrbitViewPhase;
  /** 区間の始めからの時刻 [s] */
  t: number;
  /** 蝕の中か（`undefined` なら蝕の行を出さない。太陽が中心のとき） */
  eclipse?: OrbitViewEclipseKind | null;
}) {
  const m = useT().conditions.viewer;
  return (
    <dl
      data-testid="viewer-readout"
      className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-0.5 text-ink-3 text-xs sm:grid-cols-[auto_minmax(0,1fr)_auto_minmax(0,1fr)]"
    >
      <dt>{m.readout.phase}</dt>
      <dd className="min-w-0 truncate text-ink">{title}</dd>
      <dt>{m.readout.elapsed}</dt>
      <dd className="text-ink">
        <Formatted si={t} dimension="Time" fallback="…" />
      </dd>
      <dt>{m.readout.start}</dt>
      <dd className="num min-w-0 break-all text-ink">{phase.start ?? "—"}</dd>
      {eclipse !== undefined && (
        <>
          <dt>{m.readout.eclipse}</dt>
          <dd className="text-ink">{eclipse ? m.eclipse[eclipse] : m.readout.sunlit}</dd>
        </>
      )}
      {phase.sun_distance && (
        <>
          <dt>{m.readout.sunDistance}</dt>
          <dd className="num min-w-0 text-ink" data-testid="viewer-sun-distance">
            {phase.sun_distance.min.display === phase.sun_distance.max.display
              ? phase.sun_distance.min.display
              : `${phase.sun_distance.min.display} – ${phase.sun_distance.max.display}`}
          </dd>
        </>
      )}
    </dl>
  );
}

/** 凡例: 蝕（本影・半影）・太陽の向き・衛星（地上軌跡では直下点）・地上局（地上軌跡だけ） */
export function ViewerLegend({
  track,
  helio = false,
  partner,
}: {
  track: boolean;
  /** 日心の見方（太陽・惑星・印の凡例。蝕と太陽の向きは出さない） */
  helio?: boolean;
  partner?: string;
}) {
  const m = useT().conditions.viewer;
  if (helio) {
    return (
      <ul className="flex flex-wrap gap-x-4 gap-y-1 text-ink-3 text-xs">
        <Item swatch="size-2.5 rounded-full bg-cat-gold">{m.helio.legend.sun}</Item>
        <Item swatch="size-2.5 rounded-full bg-ink-3">{m.helio.legend.planet}</Item>
        <Item swatch="h-0.5 w-4 border-ink-4 border-t border-dashed">{m.helio.legend.orbit}</Item>
        <Item swatch="size-2 rotate-45 bg-ink">{m.helio.legend.mark}</Item>
        <Item swatch="size-2.5 rounded-full bg-ink">{m.legend.satellite}</Item>
      </ul>
    );
  }
  return (
    <ul className="flex flex-wrap gap-x-4 gap-y-1 text-ink-3 text-xs">
      <Item swatch="h-1.5 w-4 rounded-full bg-ink/55">{m.eclipse.umbra}</Item>
      <Item swatch="h-1.5 w-4 rounded-full bg-ink/25">{m.eclipse.penumbra}</Item>
      {!track && (
        <Item swatch="size-2.5 rounded-full bg-cat-gold">
          {partner === undefined ? m.legend.sun : m.rotating.partnerDirection(partner)}
        </Item>
      )}
      <Item swatch="size-2.5 rounded-full bg-ink">{m.legend.satellite}</Item>
      {track && <Item swatch="size-2 rotate-45 bg-ink">{m.legend.station}</Item>}
    </ul>
  );
}

function Item({ swatch, children }: { swatch: string; children: string }) {
  return (
    <li className="flex items-center gap-1.5">
      <span aria-hidden className={cn("inline-block shrink-0", swatch)} />
      {children}
    </li>
  );
}
