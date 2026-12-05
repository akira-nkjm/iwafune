import { useEffect, useRef, useState } from "react";
import { scheduleSettle } from "./quiet-debounce";
import { msSinceTyped } from "./typing-clock";

/** 値の中身の同一性（呼び手が描くたびに作り直す配列・オブジェクトでも、中身が同じなら同じ） */
export function contentKey(value: unknown): string {
  return typeof value === "string" ? value : (JSON.stringify(value) ?? "");
}

/**
 * 値の変化を、打鍵が静かになるまで遅らせる（入力中に毎打鍵で問い合わせないため）。
 * 最後に打ってから `ms` たつまで待つ。打鍵が無い変更（選択肢・チェック・ボタン）は待たずに通す。
 * 待ちを重ねない（打った文字から作った値を、次の段がもう一度 `ms` 待たない）。
 *
 * **変わったかどうかは中身で見る。** 描くたびに作り直す配列を参照で比べると、待たずに通す経路が
 * 「通す → 描き直す → 新しい配列 → また通す」と無限に回る（押したボタンが効かなくなる）。
 * 文字の欄から出ても通す処理は持たない（ボタンを押す mousedown で欄から出る。そこで結果が出てレイアウトが動くと、
 * 押したボタンが指の下から動く）。確定は最後の値で検査し直すので、待っている値で確定してしまうことはない。
 */
export function useDebounced<T>(value: T, ms = 200): T {
  const [v, setV] = useState(value);
  const latest = useRef(value);
  latest.current = value;
  const key = contentKey(value);
  // biome-ignore lint/correctness/useExhaustiveDependencies: 中身（key）が変わったときだけ予約する。値は latest から読む
  useEffect(() => scheduleSettle(() => setV(latest.current), ms, msSinceTyped), [key, ms]);
  return v;
}
