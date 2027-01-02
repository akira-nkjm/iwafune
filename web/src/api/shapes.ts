import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { seg, sendBytes } from "./client";
import { keys } from "./keys";
import type { DesignView, PartRow, SavedShapeFile } from "./types";

/**
 * GLB を設計の `shapes/` に保存し、開いている形を読み直す（`POST /shapes/{file}`。CLI の `fune geometry add-shape` と同じ
 * service の関数）。同じ名前の違うファイルがあり、`replace` でなければ `already_exists` の `ApiError`。
 */
export function useSaveShapeFile() {
  const qc = useQueryClient();
  return useCallback(
    async (file: string, glb: ArrayBuffer, replace: boolean) => {
      await sendBytes<SavedShapeFile>(`/shapes/${seg(file)}${replace ? "?replace=true" : ""}`, glb);
      await qc.invalidateQueries({ queryKey: keys.shapeFile(file) });
    },
    [qc],
  );
}

/** 部品の `shape_file` の名前（無ければ null） */
export function shapeFileOf(part: PartRow | undefined): string | null {
  const value = part?.values.shape_file?.value;
  return value?.type === "text" && value.value !== "" ? value.value : null;
}

/** 呼んだ時点の設計で、部品の `shape_file` の名前を調べる（画面を描いたあとに変わっていることがある処理のため） */
export function useLatestShapeFile() {
  const qc = useQueryClient();
  return useCallback(
    (part: string) =>
      shapeFileOf(qc.getQueryData<DesignView>(keys.design)?.parts.find((p) => p.id === part)),
    [qc],
  );
}
