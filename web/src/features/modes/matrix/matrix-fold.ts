import { useState } from "react";
import type { DesignView, System } from "@/api/types";
import { readIds, writeIds } from "@/lib/stored-ids";
import { cellSymbol } from "./matrix";
import type { MatrixGroup, MatrixRow } from "./matrix-rows";

/** たたんだサブシステムの見出しの行に、モードごとに出すもの */
export interface FoldedCell {
  mode: string;
  /** オン（間欠を含む）の部品の数 */
  on: number;
  /** たたんだ中に、未保存の変更のあるセルがあるか */
  changed: boolean;
}

/** 表に出すサブシステム: たたんでいれば行は空で、見出しの行にモードごとのまとめを出す */
export interface ShownGroup extends MatrixGroup {
  /** 部品の行の数（たたんでいても数える） */
  count: number;
  /** たたんでいるときのまとめ（開いていれば null） */
  folded: FoldedCell[] | null;
}

/** サブシステムのまとまりの ID（サブシステムの無い部品のまとまりは空文字） */
export const groupKey = (group: MatrixGroup["group"]): string => group ?? "";

/** 部品の行 → モードごとのまとめ（数えるだけで、電力などの値は足さない） */
function foldedCells(rows: readonly MatrixRow[]): FoldedCell[] {
  return (rows[0]?.cells ?? []).map(({ mode }, column) => {
    const cells = rows.flatMap((r) => r.cells[column] ?? []);
    return {
      mode,
      on: cells.filter((c) => cellSymbol(c.value, c.roles.off_state) !== "—").length,
      changed: cells.some((c) => c.changed),
    };
  });
}

/**
 * たたんだサブシステムの行を外す。セルの位置の行は出ている行だけで振り直す
 * （矢印キーの移動が、たたんだ部品を飛ばして次のサブシステムへ進むように）。
 */
export function foldGroups(
  groups: readonly MatrixGroup[],
  folded: ReadonlySet<string>,
): ShownGroup[] {
  let next = 0;
  return groups.map((g) => {
    const count = g.rows.length;
    if (folded.has(groupKey(g.group))) {
      return { ...g, count, rows: [], folded: foldedCells(g.rows) };
    }
    const rows = g.rows.map((r) => {
      const row = next++;
      return { ...r, cells: r.cells.map((c) => ({ ...c, at: { ...c.at, row } })) };
    });
    return { ...g, count, rows, folded: null };
  });
}

/**
 * たたんだサブシステムと、その切り替え。閲覧者ごと・プロジェクトごとに覚える。設計のモードのページと
 * 系のタブは別の表なので、分けて覚える。既定は全部開く。
 */
export function useFoldedGroups(design: DesignView, system?: System) {
  // 同じ名前の別のプロジェクトと状態を共有しないよう、保存のキーはルートのパス
  const key = `iwafune.modes.folded.${system ?? "design"}.${design.project.root}`;
  const [folded, setFolded] = useState<ReadonlySet<string>>(() => readIds(key));
  const toggle = (id: string) =>
    setFolded((old) => {
      const next = new Set(old);
      if (!next.delete(id)) next.add(id);
      // 系のタブに今出ていないだけのサブシステムを落とさないよう、設計の部品全体から見る
      writeIds(key, next, (known) => design.parts.some((p) => groupKey(p.system) === known));
      return next;
    });
  return { folded, toggle };
}
