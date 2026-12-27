import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { seg, sendBytes } from "./client";
import { keys } from "./keys";
import type { SavedShapeFile } from "./types";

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
