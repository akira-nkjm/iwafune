import { useEffect, useState } from "react";
import type { CaseView } from "@/api/types";
import { useT } from "@/i18n";

/** 操作が済んだあとに行う、フォーカスの移し先の予約 */
type Pending =
  /** 名前を変えた: 新しい ID の行（設計の再読込で現れる）の名前変更ボタン */
  | { kind: "renamed"; id: string }
  /** 消した: 消えた行のあった位置に来た行（なければ最後の行）の名前変更ボタン */
  | { kind: "removed"; id: string; index: number };

/**
 * ケースの名前の変更・削除のあと、フォーカスを行の操作ボタンへ移す。行は ID をキーにするので、操作した行は消えて
 * ダイアログを開いたボタンが無くなり、閉じるとフォーカスが文書の先頭へ戻ってしまう（`ui/restore-focus.ts` は接続済みの要素にしか戻せない）。
 * 設計の再読込で行が入れ替わるまで待ってから移す。戻り値の `settle(行, 新しい ID か null)` を `CaseActions` の `onSettled` に渡す。
 */
export function useCaseFocus(cases: readonly CaseView[]) {
  const t = useT().conditions.caseActions;
  const [pending, setPending] = useState<Pending | null>(null);
  useEffect(() => {
    if (!pending) return;
    const rowId =
      pending.kind === "renamed"
        ? cases.find((c) => c.id === pending.id)?.id
        : cases.some((c) => c.id === pending.id)
          ? undefined
          : (cases[Math.min(pending.index, cases.length - 1)]?.id ?? "");
    if (rowId === undefined) return;
    setPending(null);
    if (!rowId) return;
    const row = document.querySelector(`tr[data-case="${CSS.escape(rowId)}"]`);
    row?.querySelector<HTMLElement>(`button[aria-label="${CSS.escape(t.rename(rowId))}"]`)?.focus();
  }, [cases, pending, t]);
  return (kase: CaseView, to: string | null) =>
    setPending(
      to === null
        ? { kind: "removed", id: kase.id, index: cases.findIndex((c) => c.id === kase.id) }
        : { kind: "renamed", id: to },
    );
}
