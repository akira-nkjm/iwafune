import { type UseQueryResult, useQueries } from "@tanstack/react-query";
import { useEffect, useMemo } from "react";
import type { BufferGeometry } from "three";
import { q } from "@/api/queries";
import type { DesignView } from "@/api/types";
import type { V3 } from "@/kit/scene3d/types";
import {
  extentOf,
  type PartShapeFile,
  parseShapeFile,
  placeShape,
  shapeFilesOf,
  sizeMismatch,
} from "./shape-file";

/** 形状ファイルについて画面に出す知らせ */
export type ShapeNotice =
  | { kind: "failed"; file: string; error: Error }
  | { kind: "size"; part: string; file: string; extent: V3; size: V3 };

export interface ShapeFiles {
  /** 部品 → 部品座標の形状（読めて、大きさが `size` と合うものだけ） */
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

/**
 * 部品に置いた形状と知らせ。描けないファイルと、大きさが `size` と合わない形状は知らせだけにし、部品は箱のまま描く。
 * `loaded` は `files` と同じ並び（再取得に失敗したファイルは、前に読めた形が `data` に残る）。
 */
export function resolveShapes(
  parts: readonly PartShapeFile[],
  files: readonly string[],
  loaded: {
    data: readonly (BufferGeometry | undefined)[];
    errors: readonly (Error | null)[];
  },
): Pick<ShapeFiles, "shapes" | "notices"> {
  const shapes = new Map<string, BufferGeometry>();
  const notices: ShapeNotice[] = [];
  files.forEach((file, i) => {
    const error = loaded.errors[i];
    if (error) notices.push({ kind: "failed", file, error });
  });
  for (const p of parts) {
    const i = files.indexOf(p.file);
    const shape = loaded.errors[i] ? undefined : loaded.data[i];
    if (!shape) continue;
    const placed = placeShape(shape, p);
    const extent = extentOf(placed);
    if (p.size && sizeMismatch(extent, p.size)) {
      placed.dispose();
      notices.push({ kind: "size", part: p.part, file: p.file, extent, size: p.size });
    } else shapes.set(p.part, placed);
  }
  return { shapes, notices };
}

/** 設計の形状ファイルを読む（同じファイルは 1 回だけ） */
export function useShapeFiles(design: DesignView): ShapeFiles {
  const parts = useMemo(() => shapeFilesOf(design), [design]);
  const files = useMemo(() => [...new Set(parts.map((p) => p.file))].sort(), [parts]);
  const loaded = useQueries({
    queries: files.map((file) => ({ ...q.shapeFile(file, parseShapeFile), retry: false })),
    combine,
  });
  const result = useMemo(
    () => ({ ...resolveShapes(parts, files, loaded), any: parts.length > 0 }),
    [parts, files, loaded],
  );
  useEffect(
    () => () => {
      for (const g of result.shapes.values()) g.dispose();
    },
    [result],
  );
  return result;
}
