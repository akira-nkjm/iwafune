import { type QueryClient, useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { keys } from "@/api/keys";
import { type OpsRequest, useApplyOps } from "@/api/ops";
import type { DesignView, Op, ViewEdge } from "@/api/types";
import { getT } from "@/i18n";

/** 系統図の配置の図（view/electrical.toml） */
export const VIEW = "electrical";

export type ViewOp = Extract<
  Op,
  { op: "set_view_layout" | "set_view_edge" | "unset_view_edge" | "reset_view" }
>;

/** 配置の編集 1 回分 */
export interface ViewEdit {
  /** 送る直前の設計から Op を作る（空なら送らない） */
  build: (design: DesignView | undefined) => ViewOp[];
  summary: string;
  /** 通ったとき。`read` は、そのあと設計を読み直せたか */
  onDone?: (read: boolean) => void;
  /** 送れなかったとき */
  onError?: () => void;
}

/** 送り終わっていない配置の編集の最後のもの */
const last = new WeakMap<QueryClient, Promise<void>>();

/**
 * 配置の編集を 1 つずつ順に送る。前の編集が済んで設計を読み直してから、その設計で Op を作り、その revision を付けて送る
 * （続けて動かしても版ずれにならず、ほかの編集者が保存した値を古い値で上書きしない）。
 */
export function enqueueViewEdit(
  qc: QueryClient,
  apply: (req: OpsRequest) => Promise<unknown>,
  { build, summary, onDone, onError }: ViewEdit,
): Promise<void> {
  const run = async () => {
    try {
      const design = qc.getQueryData<DesignView>(keys.design);
      const ops = build(design);
      if (ops.length > 0) await apply({ ops, summary, revision: design?.project.revision });
    } catch {
      onError?.();
      return;
    }
    const state = qc.getQueryState(keys.design);
    onDone?.(state?.status === "success" && !state.isInvalidated);
  };
  const next = (last.get(qc) ?? Promise.resolve()).then(run);
  last.set(qc, next);
  return next;
}

/**
 * 系統図の配置の編集を送る（`enqueueViewEdit`）。元に戻す・やり直すは画面全体の `POST /undo`・`POST /redo`
 * （`api/history.ts`。配置の編集も普通の Op なので、サーバーの履歴にほかの編集と同じ順で積まれる）。
 */
export function useViewEdits() {
  const qc = useQueryClient();
  // mutate のコールバックは最後に送った 1 回の分しか呼ばれないので、送るごとの Promise で受ける
  const { mutateAsync } = useApplyOps();
  const send = useCallback(
    (edit: ViewEdit) => void enqueueViewEdit(qc, mutateAsync, edit),
    [qc, mutateAsync],
  );
  /** 線の経路を書く・消す（`edge` を省くと消す）。`key` が null なら全体をリセット */
  const editRoute = useCallback(
    (key: string | null, edge?: ViewEdge, on: Pick<ViewEdit, "onDone" | "onError"> = {}) => {
      const op: ViewOp =
        key === null
          ? { op: "reset_view", view: VIEW }
          : edge
            ? { op: "set_view_edge", view: VIEW, key, edge }
            : { op: "unset_view_edge", view: VIEW, key };
      const t = getT().diagram;
      const summary = key === null ? t.resetLayout : edge ? t.editRoute : t.resetRoute;
      send({ build: () => [op], summary, ...on });
    },
    [send],
  );
  return { send, editRoute };
}
