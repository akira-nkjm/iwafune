import { useCallback, useState } from "react";
import type { AttrInput, CatalogItemView, DefsView } from "@/api/types";
import { useT } from "@/i18n";
import { choiceLabel } from "@/kit/forms/choice-label";
import { NativeSelect } from "@/kit/forms/NativeSelect";
import { TextInput } from "@/kit/forms/TextInput";
import { attrDef, defWithId } from "@/lib/design";
import { NozzleRows } from "@/quantity/NozzlesField";
import { type NozzleRow, nozzlesText } from "@/quantity/nozzles";
import { QuantityInput } from "@/quantity/QuantityInput";
import { Button } from "@/ui/button";
import {
  type AddValueDraft,
  addableAttributes,
  addTarget,
  mustEditInRow,
  selectAddAttr,
} from "./add-value";

/** カタログ品に値を足す行（属性・状態・値）。確定は呼び手が打った文字列のまま service に渡す */
export function CatalogAddValue({
  defs,
  item,
  onCommit,
}: {
  /** 属性の定義（足せる属性の選択肢と、値の次元） */
  defs: DefsView;
  item: CatalogItemView;
  /** 確定: 属性・状態（状態ごとでなければ null）・打った文字列（`useAttrEdit` の `set` に渡す） */
  onCommit: (attr: string, state: string | null, text: string) => void;
}) {
  const t = useT();
  const states = item.states;
  const [draft, setDraft] = useState<AddValueDraft>({
    attr: "",
    state: states[0] ?? "",
    text: null,
  });
  const { attr, state, text } = draft;
  const onValid = useCallback(
    (typed: string, ok: boolean) => setDraft((d) => ({ ...d, text: ok ? typed.trim() : null })),
    [],
  );
  const def = attrDef(defs, attr);
  const inRow = mustEditInRow(def, item.values[attr]);
  const target = inRow ? null : addTarget(def, states, state, text);
  return (
    <div className="grid grid-cols-[1fr_90px_1fr_auto] items-start gap-2">
      <NativeSelect
        size="sm"
        aria-label={t.catalog.attr}
        value={attr}
        placeholder={t.catalog.attr}
        onChange={(e) => setDraft((d) => selectAddAttr(d, e.target.value))}
        options={addableAttributes(defs.attributes).map((a) => ({
          value: a.id,
          label: defWithId(a),
        }))}
      />
      <NativeSelect
        size="sm"
        aria-label={t.catalog.state}
        value={def?.by_state ? state : ""}
        disabled={!def?.by_state || states.length === 0}
        onChange={(e) => setDraft((d) => ({ ...d, state: e.target.value }))}
        placeholder="—"
        options={states.map((s) => ({ value: s, label: s }))}
      />
      <ValueField
        key={attr}
        input={def?.input ?? null}
        dimension={def?.dimension ?? null}
        label={t.catalog.value}
        value={text ?? ""}
        onChangeValid={onValid}
      />
      <Button
        size="sm"
        disabled={!attr || !target}
        onClick={() => target && onCommit(attr, target.state, target.text)}
      >
        {t.catalog.addValue}
      </Button>
      {inRow && <p className="col-span-full px-1 text-[11px] text-ink-3">{t.catalog.editInRow}</p>}
    </div>
  );
}

/** 値の欄: 量は数と単位、選ぶ・部品を選ぶは候補から、打つはそのまま（読むのは service） */
export function ValueField({
  input,
  dimension,
  label,
  value,
  onChangeValid,
}: {
  input: AttrInput | null;
  dimension: string | null;
  label: string;
  /** 選ぶ欄に出す、選択中の値（検証を通した文字列。無ければ空） */
  value: string;
  onChangeValid: (text: string, ok: boolean) => void;
}) {
  if (input?.kind === "choice" || input?.kind === "reference")
    return (
      <NativeSelect
        size="sm"
        aria-label={label}
        value={value}
        placeholder={label}
        onChange={(e) => onChangeValid(e.target.value, e.target.value !== "")}
        options={input.choices.map((c) => ({ value: c.value, label: choiceLabel(c) }))}
      />
    );
  if (input?.kind === "nozzles") return <NozzlesValue onChangeValid={onChangeValid} />;
  if (input?.kind === "text" || input?.kind === "vector")
    return <TextValue label={label} onChangeValid={onChangeValid} />;
  return (
    <QuantityInput initial="" dimension={dimension} label={label} onChangeValid={onChangeValid} />
  );
}

/** ノズルの表（名前と向きの揃った行だけになれば有効） */
function NozzlesValue({ onChangeValid }: { onChangeValid: (text: string, ok: boolean) => void }) {
  const [rows, setRows] = useState<NozzleRow[]>([]);
  return (
    <NozzleRows
      rows={rows}
      onChange={(next) => {
        setRows(next);
        const text = nozzlesText(next);
        onChangeValid(text ?? "", text !== null);
      }}
    />
  );
}

/** 打つ値の欄（空でなければ有効） */
function TextValue({
  label,
  onChangeValid,
}: {
  label: string;
  onChangeValid: (text: string, ok: boolean) => void;
}) {
  const [typed, setTyped] = useState("");
  return (
    <TextInput
      mono
      aria-label={label}
      value={typed}
      onChange={(e) => {
        setTyped(e.target.value);
        onChangeValid(e.target.value, e.target.value.trim() !== "");
      }}
    />
  );
}
