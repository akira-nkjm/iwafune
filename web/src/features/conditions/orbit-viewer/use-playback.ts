/**
 * 軌道ビューアの時刻の再生。時刻は区間の始めからの秒。進め方（`advance`）は純粋な関数で、フックは描画のたびではなく
 * アニメーションフレームごとに時刻を進める。自動では再生を始めない（押したときだけ。動きを減らす設定でも押せば動く）。
 */
import { useEffect, useRef, useState } from "react";

/** 速さ 1 倍で、1 周（区間の時刻の幅）を再生しきる実時間 [s] */
export const PLAY_SECONDS = 24;
/** 選べる速さの倍率 */
export const SPEEDS = [1, 2, 4, 8] as const;
export type Speed = (typeof SPEEDS)[number];

/** 1 フレームの実時間の上限 [s]（タブを離れて戻ったときに時刻が飛ばないように） */
const MAX_FRAME_S = 0.1;

/**
 * 時刻 `t` を実時間 `dt` [s] だけ進める。`span` は区間の時刻の幅 [s]。周期的な軌道（`repeats`）は 1 周で先頭に戻り、
 * 1 回限りの軌道は端で止まる（`ended`）。
 */
export function advance(
  t: number,
  dt: number,
  { span, speed, repeats }: { span: number; speed: number; repeats: boolean },
): { t: number; ended: boolean } {
  if (!(span > 0)) return { t: 0, ended: true };
  const next = t + (Math.min(dt, MAX_FRAME_S) * span * speed) / PLAY_SECONDS;
  if (next < span) return { t: next, ended: false };
  return repeats ? { t: next % span, ended: false } : { t: span, ended: true };
}

/** 再生を始めるときの時刻: 終端で止まっていた 1 回限りの軌道は先頭から、それ以外は今の時刻から */
export function startTime(t: number, span: number, repeats: boolean): number {
  return t >= span && !repeats ? 0 : t;
}

/**
 * 再生を始める。解決した開始時刻を最新の時刻（`latest`）だけでなく React の状態（`setT`）にも反映する。
 * 状態が終端のままだと、最初のフレームの前に再描画が入ったとき `latest` が終端へ戻され、再生がすぐ止まる。
 */
export function beginPlayback(
  latest: { current: number },
  { span, repeats }: { span: number; repeats: boolean },
  setT: (t: number) => void,
): void {
  const start = startTime(latest.current, span, repeats);
  if (start === latest.current) return;
  latest.current = start;
  setT(start);
}

/** 再生の状態と、アニメーションフレームごとに時刻を進める仕掛け */
export function usePlayback({
  t,
  setT,
  span,
  repeats,
}: {
  t: number;
  setT: (t: number) => void;
  span: number;
  repeats: boolean;
}) {
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeed] = useState<Speed>(1);
  const latest = useRef(t);
  latest.current = t;
  useEffect(() => {
    if (!playing || !(span > 0)) return;
    let frame = 0;
    let last: number | null = null;
    // 端で止まったあとに再生ボタンを押したときは、先頭から（再生中に終端へ動かしたときは止める）
    beginPlayback(latest, { span, repeats }, setT);
    const tick = (now: number) => {
      if (last !== null) {
        const r = advance(latest.current, (now - last) / 1000, { span, speed, repeats });
        latest.current = r.t;
        setT(r.t);
        if (r.ended) {
          setPlaying(false);
          return;
        }
      }
      last = now;
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [playing, span, speed, repeats, setT]);
  return { playing, setPlaying, speed, setSpeed };
}

/**
 * 再生中の表示用の時刻: `active`（再生中）の間は `ms` ごとにだけ更新する（時刻の表示は API の整形を呼ぶので、
 * フレームごとの値のまま渡すと要求が増える）。止まっているときは値そのまま。
 */
export function useSampled(value: number, ms: number, active: boolean): number {
  const [state, setState] = useState({ active, shown: value });
  const latest = useRef(value);
  latest.current = value;
  // 再生を始めた描画から今の時刻を出す（次の更新まで古い値を出さない）
  const next = sampledState(state, value, active);
  if (next !== state) setState(next);
  useEffect(() => {
    if (!active) return;
    const id = setInterval(() => setState((s) => ({ ...s, shown: latest.current })), ms);
    return () => clearInterval(id);
  }, [active, ms]);
  return active ? next.shown : value;
}

/** 間引きの状態の遷移: 止まっていたものが再生に変わったら今の値を取り込む。ほかは同じ状態のまま（再生の印だけ追う） */
export function sampledState(
  state: { active: boolean; shown: number },
  value: number,
  active: boolean,
): { active: boolean; shown: number } {
  if (state.active === active) return state;
  return { active, shown: active ? value : state.shown };
}
