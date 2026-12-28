import { type QueryClient, useQueryClient } from "@tanstack/react-query";
import { useSyncExternalStore } from "react";
import { keys } from "./keys";
import { currentRevision } from "./queries";

/** 編集がもとにした設計と、サーバーでの進み具合（編集の mutation の context に入れる） */
export interface EditBase {
  /** 編集のもとにした設計の revision（サーバーに送るもの） */
  revision: string | null;
  /** サーバーが書き終えたか（そのあとの読み直しは、まだ続いていることがある） */
  written?: boolean;
  /** 書き終えたあとに取り消し・やり直しが通ったか（`markStepped`） */
  stepped?: boolean;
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

/** まだ終わっていない編集（読み直しの途中のものも含む）が、送る前に残したもの */
function pendingEdits(qc: QueryClient): EditBase[] {
  return qc
    .getMutationCache()
    .findAll({ mutationKey: keys.applyOps, status: "pending" })
    .flatMap((m) => (m.state.context ? [m.state.context as EditBase] : []));
}

/**
 * 取り消し・やり直しが通ったときに呼ぶ。設計が編集の前の revision に戻ると、書き終えて読み直しだけが残っている編集を、
 * `useEditingFrom` がこれから書く編集と見分けられないので、印を付けておく
 */
export function markStepped(qc: QueryClient) {
  for (const edit of pendingEdits(qc)) if (edit.written) edit.stepped = true;
}

/**
 * `revision` の設計をもとに送った編集が、まだ終わっていないか。読み直した新しい設計を描けば、ほかの導出データの読み直しを
 * 待たずに false になる。その間に同じ設計を元にした編集を送ると版ずれで弾かれるので、始めさせないために見る。
 */
export function useEditingFrom(revision: string | undefined): boolean {
  const qc = useQueryClient();
  const editing = () =>
    revision !== undefined && pendingEdits(qc).some((e) => e.revision === revision && !e.stepped);
  return useSyncExternalStore(
    (notify) => qc.getMutationCache().subscribe(notify),
    editing,
    editing,
  );
}
