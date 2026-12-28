import { type Mutation, type QueryClient, useQueryClient } from "@tanstack/react-query";
import { useSyncExternalStore } from "react";
import { keys } from "./keys";
import { currentRevision } from "./queries";

/** 編集がもとにした設計と、サーバーでの進み具合（編集の mutation の context に入れる） */
export interface EditBase {
  /** 編集のもとにした設計の revision（サーバーに送るもの） */
  revision: string | null;
  /** サーバーが書き終えたか（そのあとの読み直しは、まだ続いていることがある） */
  written?: boolean;
  /** 終わらないうちに取り消し・やり直しが通ったか（`markStepped`） */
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

/** まだ終わっていない編集の mutation（読み直しの途中のものも含む） */
const pendingEdits = (qc: QueryClient) =>
  qc.getMutationCache().findAll({ mutationKey: keys.applyOps, status: "pending" });

/** 編集の mutation が、送る前に残したもの */
const editBase = (m: Mutation) => m.state.context as EditBase | undefined;

/**
 * 取り消し・やり直しが通ったときに呼ぶ。設計が編集の前の revision に戻ると、書き終えて読み直しだけが残っている編集を、
 * `useEditingFrom` がこれから書く編集と見分けられないので、印を付けておく。編集が通った返事は、取り消しの返事よりあとに
 * 届くことがあるので、書き終えたとまだ分からない編集にも付ける
 */
export function markStepped(qc: QueryClient) {
  for (const m of pendingEdits(qc)) {
    const edit = editBase(m);
    if (edit) edit.stepped = true;
  }
}

/** 編集が通ったときに呼ぶ。mutation は読み直しが終わるまで何も知らせないので、`useEditingFrom` に見直させる */
export function markWritten(qc: QueryClient, edit: EditBase) {
  edit.written = true;
  const mutation = pendingEdits(qc).find((m) => editBase(m) === edit);
  if (mutation)
    qc.getMutationCache().notify({ type: "updated", mutation, action: { type: "continue" } });
}

/**
 * `revision` の設計をもとに送った編集が、まだ終わっていないか。読み直した新しい設計を描けば、ほかの導出データの読み直しを
 * 待たずに false になる。その間に同じ設計を元にした編集を送ると版ずれで弾かれるので、始めさせないために見る。
 */
export function useEditingFrom(revision: string | undefined): boolean {
  const qc = useQueryClient();
  const editing = () =>
    revision !== undefined &&
    pendingEdits(qc).some((m) => {
      const edit = editBase(m);
      return edit?.revision === revision && !(edit.written && edit.stepped);
    });
  return useSyncExternalStore(
    (notify) => qc.getMutationCache().subscribe(notify),
    editing,
    editing,
  );
}
