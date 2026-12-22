import { lazy, Suspense, useState } from "react";
import type { PowerModeView } from "@/api/types";
import { localized, useT } from "@/i18n";
import { Empty } from "@/kit/feedback/Empty";
import { Loading, SkeletonBlock, SkeletonPanel } from "@/kit/feedback/Loading";
import { QueryState } from "@/kit/feedback/QueryState";
import { Refreshable } from "@/kit/feedback/Refreshable";
import { Panel } from "@/kit/panel/Panel";
import { PanelHeader } from "@/kit/panel/PanelHeader";
import { PowerControls } from "./PowerControls";
import { PowerOutline } from "./PowerOutline";
import { powerModesOf, usePowerModes } from "./use-power-modes";

const SeriesChart = lazy(() =>
  import("@/analysis/SeriesChart").then((m) => ({ default: m.SeriesChart })),
);

/** 選んだケースの電源の時系列（問い合わせは `usePowerModes`。描くのは `PowerSeriesView`）。 */
export function PowerSeries({ kase }: { kase: string | null }) {
  const query = usePowerModes(kase);
  return (
    <QueryState query={query} skeleton={<SkeletonPanel lines={6} />}>
      {(view) => (
        <Refreshable active={query.isFetching}>
          <PowerSeriesView modes={powerModesOf(view)} />
        </Refreshable>
      )}
    </QueryState>
  );
}

/** API のグラフ定義を選択モードだけ描く。全チャートで時間・ホバーを共有する。 */
export function PowerSeriesView({ modes }: { modes: PowerModeView[] }) {
  const t = useT();
  const [selected, setSelected] = useState<string>();
  const mode = modes.find((m) => m.id === selected) ?? modes[0];
  const charts = mode?.charts ?? [];
  const items = charts.map((chart) => ({
    id: `power-chart-${chart.id}`,
    label: localized(chart.label.label, chart.label.label_en),
  }));
  return (
    <div className="space-y-5">
      <PowerControls modes={modes} selected={mode?.id} onSelect={setSelected} />
      <BandLegend charts={charts} umbra={t.modes.umbra} penumbra={t.modes.penumbra} />
      {charts.length === 0 ? (
        <Empty>{t.systems.noSeries}</Empty>
      ) : (
        <PowerOutline items={items}>
          {charts.map((chart) => (
            <section key={chart.id} id={`power-chart-${chart.id}`} className="scroll-mt-6">
              <Panel>
                <PanelHeader title={localized(chart.label.label, chart.label.label_en)} />
                <Suspense
                  fallback={
                    <Loading>
                      <SkeletonBlock className="h-56 w-full" />
                    </Loading>
                  }
                >
                  <SeriesChart series={chart.series} timeline={chart} syncId="power-timeline" />
                </Suspense>
              </Panel>
            </section>
          ))}
        </PowerOutline>
      )}
    </div>
  );
}

/** グラフの帯の凡例（本影を濃く、半影を薄く。モードは上の選択で 1 つに決まるので帯にしない） */
function BandLegend({
  charts,
  umbra,
  penumbra,
}: {
  charts: PowerModeView["charts"];
  umbra: string;
  penumbra: string;
}) {
  const bands = charts.flatMap((c) => c.bands);
  // 幅のない帯（1 サンプルだけ）は描かれないので数えない
  const umbras = bands.filter((b) => b.shadow === "umbra" && b.end > b.start);
  // 本影の帯と同じ区間にしかない半影の帯は、淡い領域として見えないので凡例に出さない
  const has = (phase: "umbra" | "penumbra") =>
    phase === "umbra"
      ? umbras.length > 0
      : bands.some(
          (b) =>
            b.shadow === "penumbra" &&
            b.end > b.start &&
            !umbras.some((u) => u.start <= b.start && b.end <= u.end),
        );
  const items = [
    { phase: "penumbra" as const, label: penumbra, swatch: "bg-ink-4/20" },
    { phase: "umbra" as const, label: umbra, swatch: "bg-ink-4/50" },
  ].filter((i) => has(i.phase));
  if (items.length === 0) return null;
  return (
    <div className="flex items-center gap-3 text-ink-3 text-xs">
      {items.map((i) => (
        <span key={i.phase} className="flex items-center gap-1.5">
          <span aria-hidden="true" className={`inline-block size-2.5 rounded-sm ${i.swatch}`} />
          {i.label}
        </span>
      ))}
    </div>
  );
}
