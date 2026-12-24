import { useState } from "react";
import type { NozzleView, ValueView } from "@/api/types";
import { useT } from "@/i18n";
import { TextInput } from "@/kit/forms/TextInput";
import { Button } from "@/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/ui/popover";
import { valueText } from "./format";
import {
  hasSeparator,
  type NozzleRow,
  newNozzle,
  nozzlesText,
  rowsOf,
  rowsToOpen,
  type SentRows,
} from "./nozzles";

/** ノズルの表（1 行 1 本。名前・噴射の向き・位置・半角と、行の削除・追加）。打った文字を読むのは service */
export function NozzleRows({
  rows,
  onChange,
  disabled,
}: {
  rows: readonly NozzleRow[];
  onChange: (rows: NozzleRow[]) => void;
  disabled?: boolean;
}) {
  const t = useT().quantity.nozzles;
  const edit = (key: number, patch: Partial<NozzleView>) =>
    onChange(rows.map((r) => (r.key === key ? { ...r, ...patch } : r)));
  const columns = [
    { id: "name", label: t.name, example: "a" },
    { id: "exhaust", label: t.exhaust, example: "0 0 -1" },
    { id: "position", label: t.position, example: "20 0 -50 mm" },
    { id: "half_angle", label: t.halfAngle, example: "20 deg" },
  ] as const;
  return (
    <div className="flex flex-col gap-1">
      {rows.length > 0 && (
        <table className="w-full text-xs">
          <thead>
            <tr>
              {columns.map((c) => (
                <th key={c.id} className="px-1 pb-1 text-left font-normal text-ink-3">
                  {c.label}
                </th>
              ))}
              <th>
                <span className="sr-only">{t.remove}</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.key}>
                {columns.map((c) => (
                  <td key={c.id} className="p-0.5">
                    <TextInput
                      mono
                      size="sm"
                      className="w-full"
                      aria-label={`${r.name} ${c.label}`}
                      placeholder={c.example}
                      value={r[c.id] ?? ""}
                      disabled={disabled}
                      onChange={(e) => edit(r.key, { [c.id]: e.target.value })}
                    />
                  </td>
                ))}
                <td className="p-0.5">
                  <Button
                    size="sm"
                    variant="ghost"
                    disabled={disabled}
                    aria-label={`${t.remove}: ${r.name}`}
                    onClick={() => onChange(rows.filter((x) => x.key !== r.key))}
                  >
                    {t.remove}
                  </Button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <div>
        <Button
          size="sm"
          variant="ghost"
          disabled={disabled}
          onClick={() => onChange([...rows, newNozzle(rows)])}
        >
          {t.add}
        </Button>
      </div>
      {hasSeparator(rows) && <p className="px-1 text-[11px] text-neg-ink">{t.separator}</p>}
      <p className="px-1 text-[11px] text-ink-3">{t.hint}</p>
    </div>
  );
}

/** 詳細の行の欄: 今のノズルを 1 行で出し、押すと表を開いて直す（まとめて 1 回の編集として確定する） */
export function NozzlesEditor({
  value,
  label,
  onCommit,
  disabled,
}: {
  value: ValueView | undefined;
  /** パラメーターのパス */
  label: string;
  onCommit: (text: string) => void;
  disabled?: boolean;
}) {
  const t = useT().quantity;
  const [draft, setDraft] = useState<NozzleRow[] | null>(null);
  // 確定した表。保存が弾かれると値は変わらないので、次に開いたとき打った内容から直せるように残す。
  // 値が変わったら（保存が通ったら）忘れる: 残すと、undo で前の値に戻ったときに打った内容のほうが出てしまう
  const [sent, setSent] = useState<SentRows | null>(null);
  const current = nozzlesText(rowsOf(value));
  if (sent && sent.over !== current) setSent(null);
  const text = draft && nozzlesText(draft);
  return (
    <Popover
      open={draft !== null}
      onOpenChange={(open) => setDraft(open ? rowsToOpen(sent, value) : null)}
    >
      <PopoverTrigger asChild>
        <button
          type="button"
          disabled={disabled}
          aria-label={t.edit(label)}
          title={valueText(value)}
          className="max-w-full truncate rounded-[6px] px-1 py-0.5 text-left font-mono text-[12px] enabled:hover:bg-accent-tint"
        >
          {valueText(value)}
        </button>
      </PopoverTrigger>
      <PopoverContent className="w-[34rem] max-w-[95vw] p-2">
        <p className="mb-1 px-1 font-mono text-[11px] text-ink-3">{label}</p>
        <NozzleRows rows={draft ?? []} onChange={setDraft} />
        <div className="mt-2 flex justify-end">
          <Button
            size="sm"
            disabled={!text || text === current}
            onClick={() => {
              if (draft && text) {
                setSent({ rows: draft, over: current });
                onCommit(text);
              }
              setDraft(null);
            }}
          >
            {t.nozzles.apply}
          </Button>
        </div>
      </PopoverContent>
    </Popover>
  );
}
