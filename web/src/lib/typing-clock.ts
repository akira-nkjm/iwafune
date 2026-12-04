/**
 * 最後に文字を打った時刻（問い合わせを待たせるのは「打っている間」だけにするための時計）。
 * 文字入力の欄（テキスト・数値・テキストエリア）の `input` だけを数える。選択肢・チェック・ボタンの操作は打鍵ではない。
 */

const TEXT_INPUT_TYPES = new Set([
  "text",
  "search",
  "email",
  "url",
  "tel",
  "password",
  "number",
  "date",
  "time",
  "datetime-local",
  "month",
  "week",
]);

/** 文字を打つ欄か（`input` の type が文字入力、テキストエリア、contenteditable） */
export function isTextEntry(
  el: { tagName?: string; type?: string; isContentEditable?: boolean } | null | undefined,
): boolean {
  if (!el) return false;
  if (el.isContentEditable) return true;
  const tag = el.tagName?.toLowerCase();
  if (tag === "textarea") return true;
  return tag === "input" && TEXT_INPUT_TYPES.has((el.type ?? "text").toLowerCase());
}

let lastTypedAt: number | null = null;

/** 打鍵があったことを記録する（`input` イベントの購読と、テストが呼ぶ） */
export function markTyped(now: number = Date.now()): void {
  lastTypedAt = now;
}

/** 最後の打鍵からの経過（ms）。打っていなければ `Infinity` */
export function msSinceTyped(now: number = Date.now()): number {
  return lastTypedAt === null ? Number.POSITIVE_INFINITY : now - lastTypedAt;
}

/** テストの後始末 */
export function resetTypingClock(): void {
  lastTypedAt = null;
}

if (typeof document !== "undefined") {
  document.addEventListener(
    "input",
    (e) => {
      if (isTextEntry(e.target as HTMLElement | null)) markTyped();
    },
    true,
  );
}
