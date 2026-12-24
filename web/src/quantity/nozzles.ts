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

/** 確定のために送った表と、そのとき書かれていた値（文字列） */
export interface SentRows {
  rows: NozzleRow[];
  over: string | null;
}

/**
 * 表を開いたときの行。送ったのに値が変わっていない（保存が弾かれた・届かなかった）なら、打った内容から直せるよう送った行、
 * ほかは書かれている値の行
 */
export function rowsToOpen(sent: SentRows | null, value: ValueView | undefined): NozzleRow[] {
  const rows = rowsOf(value);
  return sent && sent.over === nozzlesText(rows) ? sent.rows : rows;
}

/** 足す行（名前は a, b, … のうち使っていないもの。ほかは空） */
export function newNozzle(rows: readonly NozzleRow[]): NozzleRow {
  const used = new Set(rows.map((r) => r.name));
  const name = [..."abcdefghijklmnopqrstuvwxyz"].find((c) => !used.has(c)) ?? "";
  const key = Math.max(-1, ...rows.map((r) => r.key)) + 1;
  return { key, name, exhaust: "", position: null, half_angle: null };
}

/**
 * 欄に打つと、欄や行の区切りとして読まれてしまう文字と語（`fune set` の書き方の区切り）。
 * 空白は service の読み方（Unicode の White_Space）に合わせる。`\s` は U+0085 を含まない。
 */
const SEPARATOR = /[;:]|(^|[\p{White_Space},])(exhaust|position|half_angle)($|[\p{White_Space},])/u;

/** 欄の中に区切りがあるか（そのままつなぐと、見えている表と違う行や欄になる） */
export function hasSeparator(rows: readonly NozzleRow[]): boolean {
  return rows.some(
    (r) =>
      // 名前には欄の語（`position` など）も使える
      [r.exhaust, r.position ?? "", r.half_angle ?? ""].some((c) => SEPARATOR.test(c)) ||
      /[;:]/.test(r.name),
  );
}

/**
 * 表 → `fune set` と同じ書き方の 1 つの文字列（`a: exhaust 0 0 -1, position 20 0 -50 mm, half_angle 20 deg; b: …`）。
 * 値としての確かめは service がする。行が無い、名前か向きが空の行がある、欄の中に区切りがある（[`hasSeparator`]）なら null（まだ確定できない）。
 */
export function nozzlesText(rows: readonly NozzleRow[]): string | null {
  if (rows.length === 0 || hasSeparator(rows)) return null;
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
