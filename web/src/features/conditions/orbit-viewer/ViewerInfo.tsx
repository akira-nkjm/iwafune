import { useEnumLabel } from "@/api/labels";
import type { CentralBody, OrbitViewPhase, OrbitViewStation } from "@/api/types";
import { useT } from "@/i18n";
import { cn } from "@/lib/cn";
import { toneVar } from "@/lib/tone";
import { Formatted } from "@/quantity/Formatted";
import { earthHiddenAt } from "./heliocentric-model";
import { sampleIndex, stationTone, visibleStationsAt } from "./overlay-model";
import { revolutionAt, revolutionStarts } from "./revolutions";
import type { Shadow } from "./view-model";

/** この時刻の値。左の欄の下に置く。日付・高度・距離は最も近いサンプル、可視はその時刻の区間を読む。 */
export function ViewerReadout({
  title,
  phase,
  stations,
  t,
  shadows,
  nameShadows = false,
}: {
  title: string;
  phase: OrbitViewPhase;
  stations: readonly OrbitViewStation[];
  /** 区間の始めからの時刻 [s] */
  t: number;
  /** 入っている影（天体ごと。空なら日照中）。`undefined` なら蝕の行を出さない（太陽が中心のとき） */
  shadows?: readonly Shadow[];
  /** どの天体の影かを書くか（中心天体のほかにも影を作る天体があるとき） */
  nameShadows?: boolean;
}) {
  const m = useT().conditions.viewer;
  const shadowName = useShadowName();
  const i = sampleIndex(phase, t);
  const date = phase.readouts?.dates[i];
  const altitude = phase.readouts?.altitude?.[i];
  const starts = revolutionStarts(phase);
  const distances = phase.readouts?.distances;
  const hidden = earthHiddenAt(phase, t);
  const visible = visibleStationsAt(phase, stations, t);
  // 項目名の長さで値の列が潰れないように、列の幅は中身によらず決める
  return (
    <dl
      data-testid="viewer-readout"
      className="grid grid-cols-[minmax(0,5fr)_minmax(0,6fr)] gap-x-3 gap-y-0.5 text-ink-3 text-xs"
    >
      <dt>{m.readout.phase}</dt>
      <dd className="min-w-0 truncate text-ink">{title}</dd>
      <dt>{m.readout.elapsed}</dt>
      <dd className="text-ink">
        <Formatted si={t} dimension="Time" fallback="…" />
      </dd>
      {starts.length > 0 && (
        <>
          <dt>{m.readout.revolution}</dt>
          <dd className="num text-ink" data-testid="viewer-revolution">
            {revolutionAt(starts, t) + 1} / {starts.length}
          </dd>
        </>
      )}
      {altitude && (
        <>
          <dt>{m.readout.altitude}</dt>
          <dd className="num min-w-0 text-ink" data-testid="viewer-altitude">
            {altitude}
          </dd>
        </>
      )}
      <dt>{m.readout.start}</dt>
      <dd className="num min-w-0 break-all text-ink">{phase.start ?? "—"}</dd>
      {date && (
        <>
          <dt>{m.readout.date}</dt>
          <dd className="num min-w-0 break-all text-ink">
            <time data-testid="viewer-date" dateTime={date}>
              {date}
            </time>
          </dd>
        </>
      )}
      {stations.length > 0 && (
        <>
          <dt>{m.readout.visibleStations}</dt>
          <dd className="min-w-0 break-words text-ink" data-testid="viewer-visible-stations">
            {phase.earth_overlay?.visibility_error
              ? m.readout.visibilityUnavailable
              : visible.map((s) => s.name).join(", ") || m.readout.noVisibleStations}
          </dd>
        </>
      )}
      {shadows !== undefined && (
        <>
          <dt>{m.readout.eclipse}</dt>
          <dd className="min-w-0 text-ink" data-testid="viewer-eclipse">
            {shadows.map((s) => (nameShadows ? shadowName(s) : m.eclipse[s.kind])).join(", ") ||
              m.readout.sunlit}
          </dd>
        </>
      )}
      {phase.sun_distance && (
        <>
          <dt>{m.readout.sunDistanceRange}</dt>
          <dd className="num min-w-0 text-ink">
            {phase.sun_distance.min.display === phase.sun_distance.max.display
              ? phase.sun_distance.min.display
              : `${phase.sun_distance.min.display} – ${phase.sun_distance.max.display}`}
          </dd>
        </>
      )}
      {distances && (
        <>
          <dt>{m.readout.sunDistance}</dt>
          <dd className="num min-w-0 text-ink" data-testid="viewer-sun-distance">
            {distances.sun[i]}
          </dd>
          <dt>{m.readout.earthDistance}</dt>
          <dd className="num min-w-0 text-ink" data-testid="viewer-earth-distance">
            {distances.earth[i]}
          </dd>
          <dt>{m.readout.lightTime}</dt>
          <dd className="num min-w-0 text-ink" data-testid="viewer-light-time">
            {distances.light_time[i]}
          </dd>
        </>
      )}
      {hidden !== null && (
        <>
          <dt>{m.readout.earthSight}</dt>
          <dd className="min-w-0 text-ink" data-testid="viewer-earth-sight">
            {hidden ? m.readout.earthHidden : m.readout.earthClear}
          </dd>
        </>
      )}
    </dl>
  );
}

/** 中心天体でない天体の影の見本（色は `OTHER_SHADOW_TONE`、濃さは中心天体の影と同じ） */
const OTHER_SHADOW_SWATCH = { umbra: "bg-cat-violet/55", penumbra: "bg-cat-violet/25" };

/** 影の名前（「地球の本影」） */
function useShadowName(): (s: Shadow) => string {
  const t = useT();
  const label = useEnumLabel();
  return (s) =>
    t.modes.shadowOf(label("central_body", s.caster), t.conditions.viewer.eclipse[s.kind]);
}

/** 凡例: 蝕（本影・半影。中心天体のほかにも影を作る天体があれば、天体ごとに名前つき）・太陽の向き・衛星（地上軌跡では直下点）・地上局と可視範囲 */
export function ViewerLegend({
  track,
  helio = false,
  partner,
  stations,
  footprint,
  central,
  others = [],
}: {
  track: boolean;
  /** 日心の見方（太陽・惑星・印の凡例。蝕と太陽の向きは出さない） */
  helio?: boolean;
  partner?: string;
  stations: readonly OrbitViewStation[];
  footprint: boolean;
  /** 中心天体と、ほかの天体の影（`otherShadows`） */
  central: CentralBody;
  others?: readonly Shadow[];
}) {
  const m = useT().conditions.viewer;
  const shadowName = useShadowName();
  const own = (kind: Shadow["kind"]) =>
    others.length > 0 ? shadowName({ caster: central, kind }) : m.eclipse[kind];
  if (helio) {
    return (
      <ul className="flex flex-wrap gap-x-4 gap-y-1 text-ink-3 text-xs">
        <Item swatch="size-2.5 rounded-full bg-cat-gold">{m.helio.legend.sun}</Item>
        <Item swatch="size-2.5 rounded-full bg-ink-3">{m.helio.legend.planet}</Item>
        <Item swatch="h-0.5 w-4 border-ink-4 border-t border-dashed">{m.helio.legend.orbit}</Item>
        <Item swatch="size-2 rotate-45 bg-ink">{m.helio.legend.mark}</Item>
        <Item swatch="h-0.5 w-4 border-ink-3 border-t">{m.helio.legend.sight}</Item>
        <Item swatch="size-2.5 rounded-full bg-ink">{m.legend.satellite}</Item>
      </ul>
    );
  }
  return (
    <ul className="flex flex-wrap gap-x-4 gap-y-1 text-ink-3 text-xs">
      <Item swatch="h-1.5 w-4 rounded-full bg-ink/55">{own("umbra")}</Item>
      <Item swatch="h-1.5 w-4 rounded-full bg-ink/25">{own("penumbra")}</Item>
      {others.map((s) => (
        <Item
          key={`${s.caster}:${s.kind}`}
          swatch={cn("h-1.5 w-4 rounded-full", OTHER_SHADOW_SWATCH[s.kind])}
        >
          {shadowName(s)}
        </Item>
      ))}
      {!track && (
        <Item swatch="size-2.5 rounded-full bg-cat-gold">
          {partner === undefined ? m.legend.sun : m.rotating.partnerDirection(partner)}
        </Item>
      )}
      <Item swatch="size-2.5 rounded-full bg-ink">{m.legend.satellite}</Item>
      {stations.length > 0 && (
        <Item swatch={cn("w-4 border-ink border-t", track && "border-dashed")}>
          {m.legend.visibility}
        </Item>
      )}
      {stations.map((s, i) => (
        <Item key={s.id} swatch="size-2 rotate-45" color={toneVar[stationTone(i)]}>
          {s.name}
        </Item>
      ))}
      {footprint && (
        <Item swatch="size-2.5 rounded-full border border-dashed">{m.overlays.footprint}</Item>
      )}
    </ul>
  );
}

function Item({ swatch, color, children }: { swatch: string; color?: string; children: string }) {
  return (
    <li className="flex items-center gap-1.5">
      <span
        aria-hidden
        style={{ backgroundColor: color }}
        className={cn("inline-block shrink-0", swatch)}
      />
      {children}
    </li>
  );
}
