import type { CommandText, RequirementText } from "@/api/types";

/** 新しい要求の欄の初期値（制約の向きは選択肢の先頭。値を読むのは service） */
export function emptyRequirementText(): RequirementText {
  return { id: "", statement: "", quantity: "", kind: "at_most" };
}

/**
 * 欄に打った文字列 → `fune requirement add|set` と同じ引数（`POST /ops/from_command`）。ID が空なら null。
 * 量・真偽・ケースの列を読むのも、空の欄を書かないのも service（ここでは文字列のまま渡す）
 */
export function requirementCommand(text: RequirementText, adding: boolean): CommandText | null {
  if (!text.id) return null;
  const shown = shownConstraint(text);
  return adding
    ? { command: "requirement_add", ...shown }
    : { command: "requirement_set", ...shown };
}

/**
 * 種別の欄に出ていない制約の値を落とす（`RequirementDialog` が出す欄と同じ: 範囲は下限・上限、それ以外は値、
 * 許容の幅は `equal` だけ）。種別を変える前に打った値が見えないまま残り、検査（`requirement.constraint_extra`）で弾かれるのを防ぐ。
 */
function shownConstraint(text: RequirementText): RequirementText {
  const { min, max, value, tolerance, min_from, max_from, value_from, tolerance_from, ...rest } =
    text;
  // 値の欄が空なら、その出典も送らない（値のない出典は service が誤りとして拒否し、空にした欄を消せなくなる）
  const source = (v: string | null | undefined, from: string | null | undefined) =>
    v?.trim() ? from : undefined;
  if (text.kind === "range")
    return {
      ...rest,
      min,
      max,
      min_from: source(min, min_from),
      max_from: source(max, max_from),
    };
  return text.kind === "equal"
    ? {
        ...rest,
        value,
        tolerance,
        value_from: source(value, value_from),
        tolerance_from: source(tolerance, tolerance_from),
      }
    : { ...rest, value, value_from: source(value, value_from) };
}
