import type { NozzleView, ValueView } from "@/api/types";

/** 編集中のノズル 1 行。`key` は行の識別（名前は編集で変わるので使わない） */
export interface NozzleRow extends NozzleView {
  key: number;
}

/** 書かれているノズル → 編集の行（未設定なら空の表） */
export function rowsOf(value: ValueView | undefined): NozzleRow[] {
  const v = value?.value;
  return v?.type === "nozzles" ? v.nozzles.map((n, key) => ({ ...n, key })) : [];
}

/** 足す行（名前は a, b, … のうち使っていないもの。ほかは空） */
export function newNozzle(rows: readonly NozzleRow[]): NozzleRow {
  const used = new Set(rows.map((r) => r.name));
  const name = [..."abcdefghijklmnopqrstuvwxyz"].find((c) => !used.has(c)) ?? "";
  const key = Math.max(-1, ...rows.map((r) => r.key)) + 1;
  return { key, name, exhaust: "", position: null, half_angle: null };
}

/**
 * 表 → `fune set` と同じ書き方の 1 つの文字列（`a: exhaust 0 0 -1, position 20 0 -50 mm, half_angle 20 deg; b: …`）。
 * 値としての確かめは service がする。行が無い、または名前か向きが空の行があれば null（まだ確定できない）。
 */
export function nozzlesText(rows: readonly NozzleRow[]): string | null {
  if (rows.length === 0) return null;
  const parts: string[] = [];
  for (const r of rows) {
    const [name, exhaust] = [r.name.trim(), r.exhaust.trim()];
    if (!name || !exhaust) return null;
    const fields = [`exhaust ${exhaust}`];
    if (r.position?.trim()) fields.push(`position ${r.position.trim()}`);
    if (r.half_angle?.trim()) fields.push(`half_angle ${r.half_angle.trim()}`);
    parts.push(`${name}: ${fields.join(", ")}`);
  }
  return parts.join("; ");
}
