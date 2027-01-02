import {
  type QueryClient,
  useIsMutating,
  useMutation,
  useQueryClient,
} from "@tanstack/react-query";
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
      await rereadShapeFile(qc, file);
    },
    [qc],
  );
}

/**
 * 保存した形状ファイルを読み直す。最初の読み込みの最中なら、無効にするだけではその読み込み（保存する前の中身かもしれない）に
 * 合流するので、先にやめさせる。
 */
export async function rereadShapeFile(qc: QueryClient, file: string): Promise<void> {
  const queryKey = keys.shapeFile(file);
  await qc.cancelQueries({ queryKey });
  await qc.invalidateQueries({ queryKey });
}

/**
 * 部品への取り込み（変換から `shape_file` を書くまで）を走らせる。`importing` は、始めた画面が消えていても、この部品への
 * 取り込みが続いている間は真。`job` は自分で失敗を扱い、reject しないこと。
 */
export function useShapeImport(part: string) {
  const mutationKey = keys.importShape(part);
  const { mutate } = useMutation({ mutationKey, mutationFn: (job: () => Promise<void>) => job() });
  return { run: mutate, importing: useIsMutating({ mutationKey }) > 0 };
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
