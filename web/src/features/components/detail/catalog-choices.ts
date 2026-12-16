import type { PartRow } from "@/api/types";

/** カタログの候補（トレード候補。無ければ選んだカタログ品だけ）と、欄を選択にするか。今のカタログと違う候補が 1 つでもあれば選べる */
export function catalogChoices(part: Pick<PartRow, "candidates" | "catalog">): {
  candidates: string[];
  selectable: boolean;
} {
  const candidates =
    part.candidates.length > 0 ? part.candidates : part.catalog ? [part.catalog] : [];
  return { candidates, selectable: candidates.some((c) => c !== part.catalog) };
}
