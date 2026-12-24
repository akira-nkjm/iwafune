import type { AttributeDefView, ValueView } from "@/api/types";

/** カタログ品に足せる属性: 欄で直せるもの（量・選ぶ・部品を選ぶ・打つ・ベクトル・ノズル）。範囲や表など欄で直せないものは除く */
export function addableAttributes(attrs: readonly AttributeDefView[]): AttributeDefView[] {
  return attrs.filter((a) => a.input.kind !== "read_only");
}

/**
 * 「値を追加」で渡す状態と文字列（足せなければ null）。状態ごとの属性は、品に状態があればその状態の値、
 * 状態を持たない品なら状態なし（共通の値）として足す。
 */
export function addTarget(
  def: Pick<AttributeDefView, "by_state"> | undefined,
  states: readonly string[],
  state: string,
  text: string | null,
): { state: string | null; text: string } | null {
  if (!def || !text) return null;
  if (!def.by_state) return { state: null, text };
  if (states.length === 0) return { state: null, text };
  return state ? { state, text } : null;
}

/**
 * 既に書かれているベクトル・ノズルか。空の欄から足すと、今の座標系やほかのノズルを見せないまま消すので、足さずに
 * 値の行で直す（座標系を書いた値は、その行が読み取り専用になる）。
 */
export function mustEditInRow(
  def: Pick<AttributeDefView, "input"> | undefined,
  value: ValueView | undefined,
): boolean {
  const kind = def?.input.kind;
  return (kind === "vector" || kind === "nozzles") && !!value && value.origin !== "unset";
}

/** 「値を追加」の行の状態: 選んだ属性・状態と、欄が検証を通した文字列（通っていなければ null） */
export interface AddValueDraft {
  attr: string;
  state: string;
  text: string | null;
}

/** 属性を切り替える。前の属性の欄で検証した文字列は、別の属性に使えないので捨てる */
export function selectAddAttr(draft: AddValueDraft, attr: string): AddValueDraft {
  return { ...draft, attr, text: null };
}
