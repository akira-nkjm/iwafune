import { notifyManager, type QueryClient, useQueryClient } from "@tanstack/react-query";
import { useSyncExternalStore } from "react";
import { keys } from "./keys";
import { currentRevision } from "./queries";

/** 編集がもとにした設計と、サーバーでの進み具合（編集の mutation の context に入れる） */
export interface EditBase {
  /** 編集のもとにした設計の revision（サーバーに送るもの） */
  revision: string | null;
  /** サーバーが書き終えたと分かったときまでに、設計を読んだ回数（まだ分からなければ undefined。`markWritten`） */
  writtenAt?: number;
}

/**
 * 編集ごとの、もとにした設計の revision。`onMutate` で決めて `mutationFn` で送る。`onMutate` の結果は `mutationFn` に渡らず、
 * 間に設計を読み直すことがあるので、それぞれがキャッシュを読むと、記録した revision と送る revision がずれる
 */
const bases = new WeakMap<object, string | null>();

/** 編集のもとにした設計の revision を決めて残す。編集が持っていなければ、キャッシュにある設計のもの */
export function fixBase(qc: QueryClient, req: { revision?: string }): string | null {
  const revision = req.revision ?? currentRevision(qc);
  bases.set(req, revision);
  return revision;
}

/** `fixBase` で決めた revision（設計をまだ読んでいなければ null）。`onMutate` を通っていなければ、いま決める */
export function baseOf(qc: QueryClient, req: { revision?: string }): string | null {
  const revision = bases.get(req);
  return revision === undefined ? fixBase(qc, req) : revision;
}

/** キャッシュの設計を読んだ回数 */
const designReads = (qc: QueryClient) => qc.getQueryState(keys.design)?.dataUpdateCount ?? 0;

/** 編集が通ったときに、設計を読み直し始める前に呼ぶ（このあとに読んだ設計には、この編集が入っている） */
export function markWritten(qc: QueryClient, edit: EditBase) {
  edit.writtenAt = designReads(qc);
}

/**
 * `revision` の設計をもとに送った編集が、その設計を元にした次の編集を弾かせうるか。次のどちらかの間は弾かせうる:
 *
 * - 送ってから、書き終えたと分かったあとに設計を読み直すまで
 * - 読み直した設計が `revision` と違い、まだ描いていない間
 *
 * ほかの導出データの読み直しは待たない。読み直したあとは、取り消しで設計が `revision` に戻っても、もう弾かせない。
 */
function blocks(qc: QueryClient, edit: EditBase | undefined, revision: string): boolean {
  if (edit?.revision !== revision) return false;
  const reread = edit.writtenAt !== undefined && designReads(qc) !== edit.writtenAt;
  return !reread || currentRevision(qc) !== revision;
}

/**
 * `revision` の設計をもとに送った編集が、まだ終わっていないか。その間に同じ設計を元にした編集を送ると版ずれで弾かれるので、
 * 始めさせないために見る。新しい設計を描けば false になる。
 */
export function useEditingFrom(revision: string | undefined): boolean {
  const qc = useQueryClient();
  const editing = () =>
    revision !== undefined &&
    qc
      .getMutationCache()
      .findAll({ mutationKey: keys.applyOps, status: "pending" })
      .some((m) => blocks(qc, m.state.context as EditBase | undefined, revision));
  return useSyncExternalStore(
    (notify) => {
      // キャッシュの知らせは描画の途中にも届くので、あとでまとめて伝える
      const later = notifyManager.batchCalls(notify);
      const stops = [qc.getMutationCache().subscribe(later), qc.getQueryCache().subscribe(later)];
      return () => {
        for (const stop of stops) stop();
      };
    },
    editing,
    editing,
  );
}
