/**
 * 図でたたんだグループと組立品の ID を、閲覧者ごと・プロジェクトごとに localStorage へ保存する（Components の
 * 一覧とは別に持つ。一覧は「既定から切り替えた枠」を覚えるが、図は既定が全部開くので、たたんだ枠そのものを覚える）。
 * 保存先が使えない環境でも動くよう、読み書きは try/catch で包む。
 */
import type { KeyValueStorage } from "@/shell/sidebar/sidebar-state";

const KEY_PREFIX = "iwafune.diagram.folded.";

function storage(): KeyValueStorage | null {
  try {
    return typeof window === "undefined" ? null : window.localStorage;
  } catch {
    return null;
  }
}

/** 保存してある、たたんだグループの ID（無い・読めないなら空） */
export function readFolded(
  project: string,
  s: KeyValueStorage | null = storage(),
): ReadonlySet<string> {
  try {
    const v = s?.getItem(KEY_PREFIX + project);
    const parsed: unknown = v ? JSON.parse(v) : [];
    return new Set(
      Array.isArray(parsed) ? parsed.filter((x): x is string => typeof x === "string") : [],
    );
  } catch {
    return new Set();
  }
}

/** たたんだグループの ID を保存する。`known` に無い ID（消えた・名前の変わったグループ）は落とす */
export function writeFolded(
  project: string,
  ids: ReadonlySet<string>,
  known: (id: string) => boolean,
  s: KeyValueStorage | null = storage(),
): void {
  try {
    s?.setItem(KEY_PREFIX + project, JSON.stringify([...ids].filter(known).sort()));
  } catch {
    // 保存できなくても、たたむ・開くはできる
  }
}
