import { useCallback } from "react";
import { type OpsRequest, useApplyOps } from "@/api/ops";
import type { Op, ViewEdge } from "@/api/types";
import { getT } from "@/i18n";

/** 系統図の配置の図（view/electrical.toml） */
export const VIEW = "electrical";

export type ViewOp = Extract<
  Op,
  { op: "set_view_layout" | "set_view_edge" | "unset_view_edge" | "reset_view" }
>;

/** 配置の編集 1 回分 */
export interface ViewEdit extends OpsRequest {
  ops: ViewOp[];
  /** 設計が変わらずに終わったとき（送れなかった・弾かれた・いまの設計と同じだった）。変わったら、新しい設計が届く */
  onUnchanged?: () => void;
}

/**
 * 系統図の配置の編集を送る。元に戻す・やり直すは画面全体の `POST /undo`・`POST /redo`（`api/history.ts`。
 * 配置の編集も普通の Op なので、サーバーの履歴にほかの編集と同じ順で積まれる）。
 */
export function useViewEdits() {
  // mutate のコールバックは最後に送った 1 回の分しか呼ばれないので、送るごとの Promise で受ける
  const { mutateAsync } = useApplyOps();
  const send = useCallback(
    ({ onUnchanged, ...req }: ViewEdit) => {
      mutateAsync(req).then(
        (r) => {
          if (r.changed.length === 0) onUnchanged?.();
        },
        () => onUnchanged?.(),
      );
    },
    [mutateAsync],
  );
  /** 線の経路を書く・消す（`edge` を省くと消す）。`key` が null なら全体をリセット。`on.revision` は `edge` を作るのに読んだ設計のもの */
  const editRoute = useCallback(
    (key: string | null, edge?: ViewEdge, on: Pick<ViewEdit, "revision" | "onUnchanged"> = {}) => {
      const op: ViewOp =
        key === null
          ? { op: "reset_view", view: VIEW }
          : edge
            ? { op: "set_view_edge", view: VIEW, key, edge }
            : { op: "unset_view_edge", view: VIEW, key };
      const t = getT().diagram;
      const summary = key === null ? t.resetLayout : edge ? t.editRoute : t.resetRoute;
      send({ ops: [op], summary, ...on });
    },
    [send],
  );
  return { send, editRoute };
}
