import { type UseQueryResult, useQueries } from "@tanstack/react-query";
import { useEffect, useMemo } from "react";
import type { BufferGeometry } from "three";
import { q } from "@/api/queries";
import type { DesignView } from "@/api/types";
import type { V3 } from "@/kit/scene3d/types";
import { extentOf, parseShapeFile, placeShape, shapeFilesOf, sizeMismatch } from "./shape-file";

/** 形状ファイルについて画面に出す知らせ */
export type ShapeNotice =
  | { kind: "failed"; file: string; error: Error }
  | { kind: "size"; part: string; file: string; extent: V3; size: V3 };

export interface ShapeFiles {
  /** 部品 → 部品座標の形状（読めたものだけ） */
  shapes: ReadonlyMap<string, BufferGeometry>;
  notices: readonly ShapeNotice[];
  /** 形状ファイルを持つ部品があるか */
  any: boolean;
}

/** 読めた形と失敗だけを取り出す（関数を替えないことで、結果が同じなら同じ値を返す） */
const combine = (results: UseQueryResult<BufferGeometry>[]) => ({
  data: results.map((r) => r.data),
  errors: results.map((r) => r.error),
});

/** 設計の形状ファイルを読む（同じファイルは 1 回だけ）。読めないものは知らせにし、部品は箱のまま描く */
export function useShapeFiles(design: DesignView): ShapeFiles {
  const parts = useMemo(() => shapeFilesOf(design), [design]);
  const files = useMemo(() => [...new Set(parts.map((p) => p.file))].sort(), [parts]);
  const loaded = useQueries({
    queries: files.map((file) => ({ ...q.shapeFile(file, parseShapeFile), retry: false })),
    combine,
  });
  const result = useMemo(() => {
    const shapes = new Map<string, BufferGeometry>();
    const notices: ShapeNotice[] = [];
    files.forEach((file, i) => {
      const error = loaded.errors[i];
      if (error) notices.push({ kind: "failed", file, error });
    });
    for (const p of parts) {
      const shape = loaded.data[files.indexOf(p.file)];
      if (!shape) continue;
      const placed = placeShape(shape, p);
      shapes.set(p.part, placed);
      const extent = extentOf(placed);
      if (p.size && sizeMismatch(extent, p.size))
        notices.push({ kind: "size", part: p.part, file: p.file, extent, size: p.size });
    }
    return { shapes, notices, any: parts.length > 0 };
  }, [parts, files, loaded]);
  useEffect(
    () => () => {
      for (const g of result.shapes.values()) g.dispose();
    },
    [result],
  );
  return result;
}
