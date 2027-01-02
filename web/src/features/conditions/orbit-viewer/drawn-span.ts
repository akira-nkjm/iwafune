/** 何周もする軌道のうち、濃く描く期間（「描く期間」）の選択肢と、時刻から決まる範囲（DOM・three.js を使わない純粋な関数）。 */
import type { OrbitViewEclipse, OrbitViewPhase } from "@/api/types";
import { revolutionStarts, timeOfTurns, turnsAt } from "./revolutions";
import { spanOf } from "./view-model";

/** 描く期間: 期間の全体、5 周、1 周、30 日 */
export type DrawnSpan = "all" | "five" | "one" | "month";

/** 時刻の範囲（区間の始めからの秒） */
export interface TimeWindow {
  from: number;
  to: number;
}

const TURNS = { five: 5, one: 1 } as const;
/** 選択肢「30 日」の長さ [s]（表示のための決まった長さ。日と秒の換算には使わない） */
const MONTH_S = 2_592_000;
/** これより多く回る軌道は、初めは 5 周だけを濃く描く */
const MANY_TURNS = 20;
/** 範囲を動かす刻み（範囲の長さに対する比）。時刻が進むたびに線を作り直さないように、まとめて動かす */
const STEP = 1 / 200;

/** 区間で選べる描く期間（期間の全体より短いものだけ。選ぶものが無ければ空） */
export function drawnSpans(phase: OrbitViewPhase | undefined): DrawnSpan[] {
  const span = spanOf(phase);
  if (!phase?.path || phase.path.repeats) return [];
  const starts = revolutionStarts(phase);
  const turns = starts.length > 0 ? turnsAt(starts, span) : 0;
  const shorter: DrawnSpan[] = [
    ...(turns > TURNS.five ? (["five"] as const) : []),
    ...(turns > TURNS.one ? (["one"] as const) : []),
    ...(span > MONTH_S ? (["month"] as const) : []),
  ];
  return shorter.length > 0 ? ["all", ...shorter] : [];
}

/** 初めの描く期間: 何周もする軌道は 5 周、ほかは全体 */
export function defaultSpan(phase: OrbitViewPhase | undefined): DrawnSpan {
  const starts = revolutionStarts(phase);
  return starts.length > 0 && turnsAt(starts, spanOf(phase)) > MANY_TURNS ? "five" : "all";
}

/** 0〜`end` の中で、`at` を中心にした長さ `length` の範囲（端の近くでは、長さを保ったまま中へ寄せる） */
function centred(at: number, length: number, end: number): [number, number] {
  const step = length * STEP;
  const from = Math.min(
    Math.max(Math.round(at / step) * step - length / 2, 0),
    Math.max(end - length, 0),
  );
  return [from, Math.min(from + length, end)];
}

/** 時刻 `t` のときに濃く描く範囲（全体なら null）。周回の数で決める範囲は、周回の長さが変わっても同じ数だけ回る */
export function drawnWindow(
  choice: DrawnSpan,
  phase: OrbitViewPhase | undefined,
  t: number,
): TimeWindow | null {
  if (choice === "all") return null;
  const span = spanOf(phase);
  if (choice === "month") {
    const [from, to] = centred(t, MONTH_S, span);
    return { from, to };
  }
  const starts = revolutionStarts(phase);
  const end = turnsAt(starts, span);
  const [from, to] = centred(turnsAt(starts, t), TURNS[choice], end);
  return { from: timeOfTurns(starts, from), to: Math.min(timeOfTurns(starts, to), span) };
}

/** 蝕の区間を範囲 `w` で切る（範囲の外の区間は除く。`w` が null ならそのまま） */
export function eclipsesWithin(
  eclipses: readonly OrbitViewEclipse[],
  w: TimeWindow | null,
): readonly OrbitViewEclipse[] {
  if (!w) return eclipses;
  return eclipses
    .filter((e) => e.end_s > w.from && e.start_s < w.to)
    .map((e) => ({
      ...e,
      start_s: Math.max(e.start_s, w.from),
      end_s: Math.min(e.end_s, w.to),
    }));
}

/**
 * スライダーの下の帯に塗る蝕の範囲（期間に対する比 0〜1）。帯の画素より細かい隙間は 1 つにまとめる（何千回もの蝕を
 * 1 つずつ描かないように）。`of` で段と天体を選ぶ。
 */
export function eclipseBands(
  eclipses: readonly OrbitViewEclipse[],
  phase: number,
  of: (e: OrbitViewEclipse) => boolean,
  span: number,
): [number, number][] {
  const gap = 1 / 2000;
  const out: [number, number][] = [];
  if (!(span > 0)) return out;
  for (const e of eclipses) {
    if (e.phase !== phase || !of(e)) continue;
    const [from, to] = [e.start_s / span, Math.min(e.end_s / span, 1)];
    const last = out[out.length - 1];
    if (last && from - last[1] < gap) last[1] = Math.max(last[1], to);
    else out.push([from, to]);
  }
  return out;
}
