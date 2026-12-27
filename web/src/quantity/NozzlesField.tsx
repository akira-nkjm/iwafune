import { useState } from "react";
import type { NozzleView, ValueView } from "@/api/types";
import { useT } from "@/i18n";
import { TextInput } from "@/kit/forms/TextInput";
import { keepsFrame } from "@/lib/design";
import { Button } from "@/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/ui/popover";
import { valueText } from "./format";
import {
  draftOf,
  hasSeparator,
  isStale,
  type NozzleDraft,
  type NozzleRow,
  newNozzle,
  nozzlesText,
  rowsOf,
} from "./nozzles";
import { ShownValue } from "./ShownValue";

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

/** 確定した表（保存の結果を待つ間と、保存が弾かれたあと、直して通すか今の値を読み込むまで持つ） */
type SentDraft = NozzleDraft & { failed: boolean };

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
  /** 確定。保存が通ったかを返す */
  onCommit: (text: string) => Promise<boolean>;
  disabled?: boolean;
}) {
  const t = useT().quantity;
  const [draft, setDraft] = useState<NozzleDraft | null>(null);
  const [sent, setSent] = useState<SentDraft | null>(null);
  const text = draft && nozzlesText(draft.rows);
  const stale = !!draft && isStale(draft, value);
  // 結果を待つ間は開けない（まだ前の値なので、開くと前の行が出る）。新しい値が届けば、保存の後処理は待たない
  const saving = !!sent && !sent.failed && !isStale(sent, value);

  const failed = sent?.failed ? sent : null;
  // 座標系を書いた値は直せない。直している間に書かれたら、打った行を写せるように表は残し、適用だけを止める
  const framed = keepsFrame(value);

  // 保存が弾かれていたら、打った内容から直せるようにその表を出す
  const open = () => setDraft(failed ? { rows: failed.rows, base: failed.base } : draftOf(value));
  // 弾かれた表は、確定せずに閉じても、直しかけのまま残す
  const close = () => {
    if (failed && draft) setSent({ ...draft, failed: true });
    setDraft(null);
  };
  const reload = () => {
    setSent(null);
    setDraft(framed ? null : draftOf(value));
  };
  const apply = async (edited: NozzleDraft, edit: string) => {
    const mine: SentDraft = { ...edited, failed: false };
    setSent(mine);
    setDraft(null);
    const saved = await onCommit(edit);
    // 結果は送信ごとに見る（待つ間に次の表を送っていたら、そちらの状態を変えない）
    setSent((now) => (now !== mine ? now : saved ? null : { ...mine, failed: true }));
  };
  if (framed && !draft && !sent) return <ShownValue value={value} reason={t.frame} />;
  return (
    <Popover open={draft !== null} onOpenChange={(next) => (next ? open() : close())}>
      <PopoverTrigger asChild>
        <button
          type="button"
          disabled={disabled || saving}
          aria-label={t.edit(label)}
          title={valueText(value)}
          className="max-w-full truncate rounded-[6px] px-1 py-0.5 text-left font-mono text-[12px] enabled:hover:bg-accent-tint"
        >
          {valueText(value)}
        </button>
      </PopoverTrigger>
      <PopoverContent className="w-[34rem] max-w-[95vw] p-2">
        <p className="mb-1 px-1 font-mono text-[11px] text-ink-3">{label}</p>
        <NozzleRows
          rows={draft?.rows ?? []}
          onChange={(rows) => setDraft((d) => d && { ...d, rows })}
        />
        {(framed || stale) && (
          <p className="mt-2 px-1 text-[11px] text-neg-ink">{framed ? t.frame : t.nozzles.stale}</p>
        )}
        <div className="mt-2 flex justify-end gap-1">
          {(framed || stale || failed) && (
            <Button size="sm" variant="ghost" onClick={reload}>
              {t.nozzles.reload}
            </Button>
          )}
          <Button
            size="sm"
            disabled={!text || framed || stale || text === nozzlesText(rowsOf(value))}
            onClick={() => draft && text && void apply(draft, text)}
          >
            {t.nozzles.apply}
          </Button>
        </div>
      </PopoverContent>
    </Popover>
  );
}
