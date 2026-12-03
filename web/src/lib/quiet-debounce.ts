/**
 * 「静かになるまで待つ」遅延の決め方（問い合わせの回数を減らしつつ、待たせすぎないため）。
 * 待つのは打鍵の途中だけ: 最後に打ってから `ms` たつまで待ち、打鍵が無い変更（選択肢・チェック・ボタン）はすぐ通す。
 * 打った文字から Op を作る段（`useCommandOps` など）の待ちのあとで、次の段（dry_run）が `ms` をもう一度待たないのもこのため。
 */

/** あと何 ms 待つか: 最後の打鍵から `ms` たつまで。打っていない（`sinceTyped` が `ms` 以上）なら 0 */
export function quietDelay(ms: number, sinceTyped: number): number {
  return Math.max(0, ms - sinceTyped);
}

/**
 * 値の変更 1 回を通す予約。`now` ms 後（打っていなければすぐ）に `settle` を呼ぶ。返す関数で取り消す。
 * 待つ間にまた打たれたら、その打鍵からあらためて `ms` 待つ。
 */
export function scheduleSettle(
  settle: () => void,
  ms: number,
  sinceTyped: () => number,
): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let cancelled = false;
  const tick = () => {
    if (cancelled) return;
    const wait = quietDelay(ms, sinceTyped());
    if (wait <= 0) {
      settle();
      return;
    }
    timer = setTimeout(tick, wait);
  };
  tick();
  return () => {
    cancelled = true;
    if (timer !== undefined) clearTimeout(timer);
  };
}
