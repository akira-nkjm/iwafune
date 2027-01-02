/**
 * 何周もする 1 回限りの軌道の周回。境の時刻（各周回の始め。区間の始めからの秒）は API の `path.revolution_starts_s` で、ここは
 * 時刻から周回を引くことと、周回ごとに時刻を送ることだけ。
 */
import type { OrbitViewPhase } from "@/api/types";

/** 何周もする軌道の、各周回の始めの時刻（繰り返す軌道と、1 周に満たない軌道では空） */
export function revolutionStarts(phase: OrbitViewPhase | undefined): readonly number[] {
  const starts = phase?.path?.revolution_starts_s ?? [];
  return starts.length > 1 ? starts : [];
}

/** 時刻 `t` が入っている周回の添字（0 から。境の時刻はあとの周回） */
export function revolutionAt(starts: readonly number[], t: number): number {
  let lo = 0;
  let hi = starts.length;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if ((starts[mid] ?? 0) <= t) lo = mid;
    else hi = mid;
  }
  return lo;
}

/** 周回 `i` の始めの時刻と長さ [s]。途中で終わる最後の周回は、その前の周回と同じ長さとみなす */
function revolution(starts: readonly number[], i: number) {
  const start = starts[i] ?? 0;
  const next = starts[i + 1];
  return { start, length: next === undefined ? start - (starts[i - 1] ?? 0) : next - start };
}

/** 1 周戻る（`by` = −1）・進む（1）: 隣の周回の、同じ割合だけ進んだ時刻（期間の端で止める） */
export function stepRevolution(
  starts: readonly number[],
  span: number,
  t: number,
  by: 1 | -1,
): number {
  const i = revolutionAt(starts, t);
  const from = revolution(starts, i);
  const to = i + by;
  if (to < 0) return 0;
  if (to >= starts.length) return span;
  const target = revolution(starts, to);
  return Math.min(span, target.start + ((t - from.start) / from.length) * target.length);
}
