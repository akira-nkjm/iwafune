import { useState } from "react";
import { useEnumOptions } from "@/api/labels";
import type { DesignView, Maturity, Op } from "@/api/types";
import { useT } from "@/i18n";
import { Field } from "@/kit/forms/Field";
import { NativeSelect } from "@/kit/forms/NativeSelect";
import { TextInput } from "@/kit/forms/TextInput";
import { defWithId, withNote } from "@/lib/design";
import { OpDialog } from "@/ops/OpDialog";
import { useOpCheck } from "@/ops/use-op-check";
import { catalogItemId, chosenScope, writableCatalogs } from "./catalog";

/**
 * カタログ品を作る（create_catalog_item）。置き先は書き込めるカタログ（API の `ProjectInfo.catalogs`）から選ぶ。
 * 部品から作ると、その部品の値を写す（copy_from_part）
 */
export function CreateCatalogDialog({
  design,
  open,
  onOpenChange,
  onDone,
}: {
  design: DesignView;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** 作ったとき（新しいカタログ品の ID） */
  onDone: (id: string) => void;
}) {
  const t = useT();
  const maturities = useEnumOptions("maturity");
  const writable = writableCatalogs(design.project);
  const [pickedScope, setScope] = useState("");
  const scope = chosenScope(writable, pickedScope);
  const [name, setName] = useState("");
  const [kind, setKind] = useState("");
  const [label, setLabel] = useState("");
  const [labelEn, setLabelEn] = useState("");
  const [maturity, setMaturity] = useState("");
  const [fromPart, setFromPart] = useState("");

  const id = scope && name ? catalogItemId(scope, name) : "";
  const kindOf = fromPart ? (design.parts.find((p) => p.id === fromPart)?.kind ?? "") : kind;
  const ops: Op[] | null =
    id && kindOf
      ? [
          {
            op: "create_catalog_item",
            id,
            kind: kindOf,
            label: label || null,
            label_en: labelEn || null,
            maturity: (maturity || null) as Maturity | null,
            copy_from_part: fromPart || null,
          },
        ]
      : null;
  // ID の規則と重複はサーバー（dry_run）が検査する
  const failed = useOpCheck(ops).failed;
  return (
    <OpDialog
      open={open}
      onOpenChange={onOpenChange}
      title={t.catalog.add}
      description={t.catalog.createDesc}
      ops={ops}
      summary={t.catalog.summaryCreate(id)}
      confirmLabel={t.common.add}
      onDone={() => onDone(id)}
    >
      {writable.length === 0 ? (
        <p className="rounded-control bg-warn-bg px-3 py-2 text-warn-ink text-xs">
          {t.catalog.noWritable}
        </p>
      ) : (
        <div className="grid grid-cols-[140px_1fr] gap-3">
          <Field label={t.catalog.scope} htmlFor="cat-scope">
            <NativeSelect
              id="cat-scope"
              value={scope}
              disabled={writable.length === 1}
              onChange={(e) => setScope(e.target.value)}
              options={writable.map((c) => ({ value: c, label: c }))}
            />
          </Field>
          <Field label={t.catalog.itemName} htmlFor="cat-name" hint={t.catalog.itemNameHint}>
            <TextInput
              id="cat-name"
              mono
              required
              aria-required="true"
              value={name}
              invalid={failed}
              onChange={(e) => setName(e.target.value)}
            />
          </Field>
        </div>
      )}
      <Field label={t.catalog.fromPart} htmlFor="cat-from">
        <NativeSelect
          id="cat-from"
          value={fromPart}
          placeholder={t.catalog.fromPartNone}
          onChange={(e) => setFromPart(e.target.value)}
          options={design.parts.map((p) => ({
            value: p.id,
            label: withNote(p.id, p.kind),
          }))}
        />
      </Field>
      {!fromPart && (
        <Field label={t.catalog.kind} htmlFor="cat-kind">
          <NativeSelect
            id="cat-kind"
            required
            aria-required="true"
            value={kind}
            placeholder="—"
            onChange={(e) => setKind(e.target.value)}
            options={design.defs.kinds.map((k) => ({ value: k.id, label: defWithId(k) }))}
          />
        </Field>
      )}
      <div className="grid grid-cols-2 gap-3">
        <Field label={t.catalog.label} htmlFor="cat-label">
          <TextInput id="cat-label" value={label} onChange={(e) => setLabel(e.target.value)} />
        </Field>
        <Field label={t.catalog.labelEn} htmlFor="cat-label-en">
          <TextInput
            id="cat-label-en"
            value={labelEn}
            onChange={(e) => setLabelEn(e.target.value)}
          />
        </Field>
      </div>
      <Field label={t.catalog.maturity} htmlFor="cat-maturity">
        <NativeSelect
          id="cat-maturity"
          value={maturity}
          placeholder="—"
          onChange={(e) => setMaturity(e.target.value)}
          options={maturities}
        />
      </Field>
    </OpDialog>
  );
}
