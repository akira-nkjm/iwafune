import type { Attachment } from "./CardNode";

/** カードの付け所の一覧に足す。同じ ID（同じ側・位置の端子）が既にあれば足さない（同じ ID のハンドルを 2 つ描かないため） */
export function withAttachment(list: Attachment[] | undefined, a: Attachment): Attachment[] {
  const have = list ?? [];
  return have.some((x) => x.id === a.id) ? have : [...have, a];
}
