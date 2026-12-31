/**
 * 閲覧者ごとに localStorage へ保存する ID の集まり（たたんだ枠など）。
 * 保存先が使えない環境（プライベートブラウズ・保存の禁止）でも動くよう、読み書きは try/catch で包む。
 */
import type { KeyValueStorage } from "@/shell/sidebar/sidebar-state";

function storage(): KeyValueStorage | null {
  try {
    return typeof window === "undefined" ? null : window.localStorage;
  } catch {
    return null;
  }
}

/** 保存してある ID（無い・読めないなら空） */
export function readIds(key: string, s: KeyValueStorage | null = storage()): ReadonlySet<string> {
  try {
    const v = s?.getItem(key);
    const parsed: unknown = v ? JSON.parse(v) : [];
    return new Set(
      Array.isArray(parsed) ? parsed.filter((x): x is string => typeof x === "string") : [],
    );
  } catch {
    return new Set();
  }
}

/** ID を保存する。`known` に無い ID（消えた・名前の変わったもの）は落とす */
export function writeIds(
  key: string,
  ids: ReadonlySet<string>,
  known: (id: string) => boolean,
  s: KeyValueStorage | null = storage(),
): void {
  try {
    s?.setItem(key, JSON.stringify([...ids].filter(known).sort()));
  } catch {
    // 保存できなくても、画面の操作はできる
  }
}
