import type {
  DesignView,
  NodeSeries,
  PartHeat,
  ThermalSteadyOutput,
  ThermalTransientOutput,
} from "@/api/types";
import type { JointAngles } from "@/kit/scene3d/types";
import { type HeatScale, heatRatio, heatScaleOfValues } from "@/lib/heat-scale";
import { heatHex, type Scheme, toneHexFor } from "@/lib/tone";

/** 熱画像に使う温度の出どころ: 全ケースの最悪（API の `part_heat`）・定常の 1 ケース・非定常のある時刻 */
export type HeatSource =
  | { kind: "worst" }
  | { kind: "case"; id: string }
  | { kind: "transient"; index: number };

/** 非定常の節点ごとの温度の時系列（API の `node_series`。節点の名前は `part_heat` の `node` と同じ） */
export interface TransientTemperatures {
  /** 経過時間 [s] */
  t: number[];
  /** 節点 ID → 温度 [K]（t と同じ長さ） */
  nodes: Map<string, number[]>;
}

/**
 * 非定常の節点ごとの温度の時系列。節点の系列は API が節点の ID ごとの 1 本にして返す（升に分けた板は各時刻で最も高い升。
 * 板をまとめる規則は service の `node_series` だけ）ので、ここは時刻と並べるだけ。系列が無ければ null。
 */
export function transientTemperatures(
  output: ThermalTransientOutput | null,
  series: readonly NodeSeries[] | undefined,
): TransientTemperatures | null {
  if (!output || output.series.t.length === 0 || !series || series.length === 0) return null;
  return { t: output.series.t, nodes: new Map(series.map((s) => [s.node, s.values])) };
}

/**
 * 色の範囲（`lib/heat-scale.ts`）。全ケースの定常の節点温度と、非定常の全時刻の節点温度の最低・最高。出どころを切り替えても
 * 同じ範囲を使うので、色の意味は変わらない。値が 1 つも無ければ null。
 */
export function heatScaleOf(
  steady: ThermalSteadyOutput | null,
  transient: TransientTemperatures | null,
): HeatScale | null {
  const values: number[] = [];
  for (const c of steady?.cases ?? []) for (const n of c.nodes) values.push(n.temperature);
  for (const series of transient?.nodes.values() ?? []) values.push(...series);
  return heatScaleOfValues(values);
}

/** 選んだ出どころでの節点の温度（節点 ID → K）。最悪は部品ごとの代表温度（`part_heat`）から節点ごとに拾う */
export function nodeTemperatures(
  source: HeatSource,
  steady: ThermalSteadyOutput | null,
  transient: TransientTemperatures | null,
  heat: readonly PartHeat[] | undefined,
): Map<string, number> {
  const out = new Map<string, number>();
  if (source.kind === "worst") {
    for (const h of heat ?? []) out.set(h.node, h.temperature.si);
  } else if (source.kind === "case") {
    const c = steady?.cases.find((x) => x.id === source.id);
    for (const n of c?.nodes ?? []) out.set(n.node, n.temperature);
  } else if (transient) {
    const i = Math.min(Math.max(source.index, 0), transient.t.length - 1);
    for (const [node, values] of transient.nodes) {
      const v = values[i];
      if (v !== undefined) out.set(node, v);
    }
  }
  return out;
}

/**
 * 3D の部品の色（部品の ID → 色）。部品と節点の対応は API の `part_heat`（`PartHeat.node`）が決め、
 * ここは「その節点の温度」を選んだ出どころの値から引いて色に写すだけ。対応が無い部品と、温度の無い節点の部品は灰色。
 */
export function partHeatColors(
  heat: readonly PartHeat[] | undefined,
  temps: ReadonlyMap<string, number>,
  scale: HeatScale,
  scheme: Scheme = "light",
): (part: string) => string {
  const nodeOf = new Map((heat ?? []).map((h) => [h.part, h.node]));
  return (part) => {
    const node = nodeOf.get(part);
    const t = node === undefined ? undefined : temps.get(node);
    return t === undefined ? toneHexFor(scheme).gray : heatHex(heatRatio(t, scale));
  };
}

/**
 * 部品を回して描く関節の角度 [rad]（温度の出どころの入熱が使ったもの）。非定常は選んだ時刻の角度（API の系列 `joint_angle`）。
 * 定常と最悪は軌道の平均で決まった時刻が無いので、`fixed` の関節だけを書かれた角度にし、追尾の関節は書かれた姿勢のまま。
 * ここでは値を選ぶだけで、角度を計算しない。
 */
export function jointAnglesOf(
  source: HeatSource,
  parts: DesignView["parts"],
  transient: ThermalTransientOutput | null,
): JointAngles {
  if (source.kind === "transient" && transient) {
    const i = Math.min(Math.max(source.index, 0), transient.series.t.length - 1);
    return new Map(
      transient.series.channels.flatMap((c) =>
        c.kind === "joint_angle" && c.subject ? [[c.subject, c.values[i] ?? 0]] : [],
      ),
    );
  }
  return new Map(
    parts.flatMap((p) => {
      const angle = p.joint_motion?.fixed_angle;
      return angle === undefined ? [] : [[p.id, angle]];
    }),
  );
}
