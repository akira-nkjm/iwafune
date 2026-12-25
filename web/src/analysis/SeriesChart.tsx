import {
  CartesianGrid,
  Legend,
  Line,
  LineChart,
  ReferenceArea,
  ReferenceLine,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import type {
  DisplayChannel as Channel,
  PowerChartView,
  DisplaySeries as Series,
} from "@/api/types";
import { localized, useT } from "@/i18n";
import { toneAt, toneVar } from "@/lib/tone";
import { NumText, numText } from "@/quantity/chart";
import { ShadowLegend, shadowColor } from "./shadows";

/** サンプルを表示だけ間引く。表示値は API の display_scale を掛ける。 */
/** 同じグラフの線すべての絶対値の最大（表示単位）。ツールチップで丸めの残り（10⁻¹⁶ など）を 0 と出すのに使う */
function peakOf(channels: readonly Channel[]): number {
  return channels.reduce(
    (m, c) => c.values.reduce((n, v) => Math.max(n, Math.abs(v * c.display_scale)), m),
    0,
  );
}

function chartData(series: Series, channels: readonly Channel[]) {
  const step = Math.max(1, Math.ceil(series.t.length / 1500));
  const data: Record<string, number>[] = [];
  for (let i = 0; i < series.t.length; i += step) {
    const row: Record<string, number> = { t: series.t[i] ?? 0 };
    for (const c of channels) {
      const v = c.values[i];
      if (v !== undefined) row[c.key] = v * c.display_scale;
    }
    data.push(row);
  }
  return data;
}

/** 系列を API の表示単位ごとに分ける。横軸は元期からの経過秒。 */
export function SeriesChart({
  series,
  title,
  timeline,
  syncId,
}: {
  series: Series;
  title?: string;
  timeline?: PowerChartView;
  syncId?: string;
}) {
  const tr = useT();
  const groups = new Map<string, Channel[]>();
  for (const c of series.channels)
    groups.set(c.display_unit, [...(groups.get(c.display_unit) ?? []), c]);
  return (
    <div className="space-y-4">
      {/* 電力のページ（timeline）は、並べたグラフ全体の上に凡例を 1 つだけ出す */}
      {!timeline && <ShadowLegend shadows={series.shadows} />}
      {[...groups.entries()].map(([unit, channels]) => (
        <figure key={unit} className="m-0">
          <figcaption className="mb-1 text-ink-3 text-xs">
            {title ? `${title} · ` : ""}
            {/* 2 本以上なら名前は凡例に出るので、見出しには繰り返さない */}
            {channels.length === 1 &&
              channels[0] &&
              localized(channels[0].label, channels[0].label_en)}
            {tr.systems.seriesUnit(unit || "—")}
          </figcaption>
          <SeriesPlot
            series={series}
            channels={channels}
            unit={unit}
            timeline={timeline}
            syncId={syncId}
          />
        </figure>
      ))}
    </div>
  );
}

function SeriesPlot({
  series,
  channels,
  unit,
  timeline,
  syncId,
}: {
  series: Series;
  channels: readonly Channel[];
  unit: string;
  timeline?: PowerChartView;
  syncId?: string;
}) {
  const tr = useT();
  const peak = peakOf(channels);
  return (
    <div className="h-56">
      <ResponsiveContainer width="100%" height="100%">
        <LineChart
          data={chartData(series, channels)}
          syncId={syncId}
          syncMethod="value"
          margin={{ top: 4, right: 12, bottom: 0, left: 0 }}
        >
          <CartesianGrid stroke="var(--color-line)" vertical={false} />
          {chartAxes(
            tr.systems.elapsed,
            timeline?.domain,
            timeline ? !timeline.show_time_axis : false,
          )}
          {shadowAreas(series.shadows)}
          {timeline?.reference !== null && timeline?.reference !== undefined && (
            <ReferenceLine
              y={timeline.reference}
              ifOverflow={timeline.id === "sunlit" ? "extendDomain" : "discard"}
              stroke="var(--color-warn)"
              strokeDasharray="4 3"
              label={
                timeline.reference_label
                  ? localized(timeline.reference_label.label, timeline.reference_label.label_en)
                  : undefined
              }
            />
          )}
          <Tooltip
            formatter={(v) =>
              typeof v === "number" ? (
                <>
                  <NumText value={v} peak={peak} /> {unit}
                </>
              ) : (
                String(v)
              )
            }
            labelFormatter={(v) => `t = ${typeof v === "number" ? numText(v) : String(v)} s`}
            contentStyle={{
              fontSize: 11,
              lineHeight: 1.35,
              padding: "6px 9px",
              borderRadius: 9,
              borderColor: "var(--color-line-strong)",
            }}
            itemStyle={{ padding: 0 }}
            labelStyle={{ marginBottom: 2 }}
            offset={14}
            wrapperStyle={{ pointerEvents: "none", zIndex: 10 }}
          />
          {/* 凡例は上に置き、下に出るツールチップと重ならないようにする */}
          {channels.length > 1 && (
            <Legend
              verticalAlign="top"
              align="right"
              wrapperStyle={{ fontSize: 11, paddingBottom: 6 }}
            />
          )}
          {channels.map((c, i) => (
            <Line
              key={c.key}
              dataKey={c.key}
              name={localized(c.label, c.label_en)}
              dot={false}
              isAnimationActive={false}
              strokeWidth={1.5}
              stroke={toneVar[toneAt(i)]}
            />
          ))}
        </LineChart>
      </ResponsiveContainer>
    </div>
  );
}

function chartAxes(elapsed: string, domain?: [number, number], hide = false) {
  return [
    <XAxis
      key="t"
      hide={hide}
      dataKey="t"
      type="number"
      domain={domain ?? ["dataMin", "dataMax"]}
      tickFormatter={(v: number) => numText(v)}
      tick={{ fontSize: 11, fill: "var(--color-ink-3)" }}
      label={{
        value: elapsed,
        position: "insideBottomRight",
        fontSize: 10,
        fill: "var(--color-ink-4)",
      }}
    />,
    <YAxis
      key="value"
      tickFormatter={(v: number) => numText(v)}
      tick={{ fontSize: 11, fill: "var(--color-ink-3)" }}
      width={56}
    />,
  ];
}

/** グラフに重ねる影の帯。半影を薄く塗り、その上に本影を濃く塗る。recharts の図の子として直接置く。 */
function shadowAreas(shadows: Series["shadows"]) {
  return (shadows ?? []).flatMap((s) =>
    [
      { phase: "penumbra", windows: s.outer, opacity: 0.12 },
      { phase: "umbra", windows: s.umbra, opacity: 0.3 },
    ].flatMap(({ phase, windows, opacity }) =>
      windows.map((w) => (
        <ReferenceArea
          key={`${s.caster}:${phase}:${w.start}`}
          x1={w.start}
          x2={w.end}
          // 間引きで最後のサンプルが落ちると、帯の端が横軸の外に出る。帯ごと消さず、軸の中だけ描く
          ifOverflow="hidden"
          fill={shadowColor(s)}
          fillOpacity={opacity}
        />
      )),
    ),
  );
}
