import type { PartRow } from "@/api/types";

/** カタログの候補（トレード候補。無ければ選んだカタログ品だけ）と、欄を選択にするか。今のカタログと違う候補が 1 つでもあれば選べる */
export function catalogChoices(part: Pick<PartRow, "candidates" | "catalog">): {
  candidates: string[];
  selectable: boolean;
} {
  const listed = part.candidates.length > 0 ? part.candidates : part.catalog ? [part.catalog] : [];
  // 今のカタログが候補に無くても選択肢に残す（無いと、表示された別の候補を選び直しても変更にならない）
  const candidates =
    part.catalog && !listed.includes(part.catalog) ? [part.catalog, ...listed] : listed;
  return { candidates, selectable: listed.some((c) => c !== part.catalog) };
}
