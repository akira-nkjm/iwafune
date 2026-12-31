/**
 * 図でたたんだグループと組立品の ID を、閲覧者ごと・プロジェクトごとに保存する（Components の
 * 一覧とは別に持つ。一覧は「既定から切り替えた枠」を覚えるが、図は既定が全部開くので、たたんだ枠そのものを覚える）。
 */
import { readIds, writeIds } from "@/lib/stored-ids";
import type { KeyValueStorage } from "@/shell/sidebar/sidebar-state";

const KEY_PREFIX = "iwafune.diagram.folded.";

/** 保存してある、たたんだグループの ID（無い・読めないなら空） */
export function readFolded(project: string, s?: KeyValueStorage | null): ReadonlySet<string> {
  return readIds(KEY_PREFIX + project, s);
}

/** たたんだグループの ID を保存する。`known` に無い ID（消えた・名前の変わったグループ）は落とす */
export function writeFolded(
  project: string,
  ids: ReadonlySet<string>,
  known: (id: string) => boolean,
  s?: KeyValueStorage | null,
): void {
  writeIds(KEY_PREFIX + project, ids, known, s);
}
