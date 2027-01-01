import type { QueryClient, QueryKey } from "@tanstack/react-query";
import { invalidatedByOps, keys, type Retired, refersToRetired } from "./keys";

/**
 * 設計から導出する問い合わせを読み直す（編集・取り消し・共有カタログの取得のあとの共通の入口）。
 * `retired`（消した・名前を変えた対象。`retiredBy`）をキーに持つ問い合わせは読み直さず、キャッシュから外す。
 * 読み直すと、画面がまだ古い対象を見ている間（移る操作は描画のあとに確定する）に、無い対象を読みに行って 404 になる。
 * まだ見ている問い合わせ（購読者がいるもの）は外せないので、そのまま残す（購読者がいなくなれば不要な問い合わせとして捨てられる）。
 */
export async function refreshDerived(qc: QueryClient, retired?: Retired): Promise<void> {
  const keep = (key: readonly unknown[]) => !retired || !refersToRetired(key, retired);
  await Promise.all(
    invalidatedByOps.map((k) =>
      qc.invalidateQueries({ queryKey: k, predicate: (query) => keep(query.queryKey) }),
    ),
  );
  if (retired)
    qc.removeQueries({
      predicate: (query) => query.getObserversCount() === 0 && !keep(query.queryKey),
    });
}

/**
 * 設計（と project）だけを読み直して待ち、ほかの導出データ（診断・解析・バジェットなど）と、設計の下の問い合わせ
 * （部品の詳細など。キーが `design` で始まる）の読み直しは始めるだけで待たない。
 * 設計の revision だけが要る呼び手（dry_run の版ずれからの回復。`ops-preview.ts`）が、画面の遅い読み直しに待たされないため。
 * 呼び手は読み直すだけで、進んだ revision での問い合わせ直しは設計を購読している側に任せる。
 * 待つのは `project` と `design` のキーそのものだけ（無効化は既定で前方一致なので、`exact` で絞る）。
 */
export async function refreshDesignFirst(qc: QueryClient): Promise<void> {
  const isDesign = (key: readonly string[]) => key === keys.project || key === keys.design;
  for (const key of invalidatedByOps) {
    if (isDesign(key)) {
      // 子のキー（`["design", "part", …]`）は待たずに始める
      void qc.invalidateQueries({
        queryKey: key,
        predicate: (query) => query.queryKey.length > key.length,
      });
    } else {
      void qc.invalidateQueries({ queryKey: key });
    }
  }
  await Promise.all(
    invalidatedByOps
      .filter(isDesign)
      .map((key) => qc.invalidateQueries({ queryKey: key, exact: true })),
  );
}

/**
 * `queryKey` の問い合わせが、無効にされたあとの読み直しを終えたら `then` を 1 回呼ぶ（もう終わっていればすぐ）。
 * 読み直しが失敗したとき・ほかの読み直しに置き換わったときは、次に読めるまで待つ。返す関数で待つのをやめる。
 */
export function afterReload(qc: QueryClient, queryKey: QueryKey, then: () => void): () => void {
  const fresh = () => {
    const state = qc.getQueryState(queryKey);
    return state?.status === "success" && !state.isInvalidated;
  };
  if (fresh()) {
    then();
    return () => {};
  }
  const stop = qc.getQueryCache().subscribe(() => {
    if (!fresh()) return;
    stop();
    then();
  });
  return stop;
}

/**
 * `afterReload` で待っているものをまとめて持つ。`stop` のあとは、待っていたものも新しく頼まれたものも呼ばない
 * （画面を離れたあとに保存が終わっても、離れた画面を動かさないため）。
 */
export function reloadWaiter(qc: QueryClient) {
  const waiting = new Set<{ stop: () => void }>();
  let stopped = false;
  return {
    after(queryKey: QueryKey, then: () => void): void {
      if (stopped) return;
      const entry = { stop: () => {} };
      waiting.add(entry);
      entry.stop = afterReload(qc, queryKey, () => {
        waiting.delete(entry);
        then();
      });
    },
    stop(): void {
      stopped = true;
      for (const entry of waiting) entry.stop();
      waiting.clear();
    },
    /** 待っている数 */
    get size(): number {
      return waiting.size;
    },
  };
}
