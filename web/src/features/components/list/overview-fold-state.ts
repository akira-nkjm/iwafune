/**
 * 一覧の枠の「既定から切り替えた」状態（たたんだ組立品・開いたグループなど）を、閲覧者ごと・プロジェクトごとに保存する。
 * 持つのは「既定の状態から切り替えた枠の ID」だけなので、既定（中が部品だけのグループはたたむ、ほかは開く）が変わる
 * 設計の編集（グループに組立品を入れる、など）のあとは、その枠は新しい既定から数える。
 */
import { readIds, writeIds } from "@/lib/stored-ids";
import type { KeyValueStorage } from "@/shell/sidebar/sidebar-state";

const KEY_PREFIX = "iwafune.components.flipped.";

/** 保存してある、切り替えた枠の ID（無い・読めないなら空） */
export function readFlipped(project: string, s?: KeyValueStorage | null): ReadonlySet<string> {
  return readIds(KEY_PREFIX + project, s);
}

/** 切り替えた枠の ID を保存する。`known` に無い ID（消えた・名前の変わった枠）は落とす */
export function writeFlipped(
  project: string,
  ids: ReadonlySet<string>,
  known: (id: string) => boolean,
  s?: KeyValueStorage | null,
): void {
  writeIds(KEY_PREFIX + project, ids, known, s);
}
