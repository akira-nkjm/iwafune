import { type ComponentType, type ReactNode, useRef, useState } from "react";
import type { AttrInput, ValueView } from "@/api/types";
import { useT } from "@/i18n";
import { CommitInput } from "@/kit/forms/CommitInput";
import { choiceLabel } from "@/kit/forms/choice-label";
import { NativeSelect } from "@/kit/forms/NativeSelect";
import { keepsFrame } from "@/lib/design";
import { useFieldError } from "@/lib/field-errors";
import { Button } from "@/ui/button";
import { choiceText } from "./attr-mode";
import { NozzlesEditor } from "./NozzlesField";
import { ShownValue } from "./ShownValue";

/** 量以外の入力欄（選ぶ・部品を選ぶ・打つ・直せない）に渡すもの。`label` はパラメーターのパス */
export interface InputFieldProps<K extends AttrInput["kind"]> {
  input: Extract<AttrInput, { kind: K }>;
  value: ValueView | undefined;
  label: string;
  /** 確定: 選んだ・打った文字列（型は service が決める。`useAttrEdit` の `set` に渡す）。保存が通ったかを返す */
  onCommit: (text: string) => Promise<boolean>;
  disabled?: boolean;
}

/** 検証で弾かれた理由をその欄（パラメーターのパス）の下に出す */
function WithError({ label, children }: { label: string; children: ReactNode }) {
  const error = useFieldError(label);
  // 理由の有無で要素の形を変えない（変えると欄が作り直され、弾かれた入力の下書きが消える）
  return (
    <span className={error ? "inline-flex min-w-0 flex-col" : "contents"}>
      {children}
      {error && <span className="px-1 text-[11px] text-neg-ink">{error}</span>}
    </span>
  );
}

/** 選び直した値（今と同じ・空の選択肢（未設定）なら null。未設定に戻すのは「戻す」の操作） */
export function changedChoice(current: string, picked: string): string | null {
  return picked && picked !== current ? picked : null;
}

/** 候補（API が返した選べる値）から選ぶ欄。今の値が候補に無くても（語彙の外・消えた部品）見失わないよう先頭に足す */
function SelectField({
  choices,
  hint,
  value,
  label,
  onCommit,
  disabled,
}: Pick<InputFieldProps<"choice">, "value" | "label" | "onCommit" | "disabled"> & {
  choices: Extract<AttrInput, { kind: "choice" }>["choices"];
  /** 候補が無いときに出す案内（足す CLI のコマンド） */
  hint?: string | null;
}) {
  const t = useT().quantity;
  const current = choiceText(value);
  // 候補の有無は今の値を足す前に決める（候補が無いのに消えた部品の値だけで欄が有効になり、案内が出ないのを避ける）
  const none = choices.length === 0;
  const options = choices.map((c) => ({ value: c.value, label: choiceLabel(c) }));
  if (current && !options.some((o) => o.value === current))
    options.unshift({ value: current, label: current });
  return (
    <WithError label={label}>
      <NativeSelect
        size="sm"
        className="w-48 max-w-full font-mono"
        aria-label={t.edit(label)}
        title={none ? (hint ?? undefined) : label}
        disabled={disabled || none}
        value={current}
        placeholder={none ? t.noCandidates : current ? undefined : t.unsetChoice}
        options={options}
        onChange={(e) => {
          const next = changedChoice(current, e.target.value);
          if (next !== null) onCommit(next);
        }}
      />
    </WithError>
  );
}

/** 決まった語彙（列挙・真偽）から選ぶ */
function ChoiceField({ input, ...rest }: InputFieldProps<"choice">) {
  return <SelectField choices={input.choices} {...rest} />;
}

/** 設計にあるもの（部品）から選ぶ。候補が無ければ足す CLI のコマンドを案内する */
function ReferenceField({ input, ...rest }: InputFieldProps<"reference">) {
  return <SelectField choices={input.choices} hint={input.add_command} {...rest} />;
}

/** 自由に打つ（Enter か欄を離れたときに確定。空では確定しない） */
function TextField({ value, label, onCommit, disabled }: InputFieldProps<"text">) {
  return (
    <WithError label={label}>
      <CommitInput
        mono
        allowEmpty={false}
        className="w-48 max-w-full"
        label={label}
        value={choiceText(value)}
        onCommit={onCommit}
        disabled={disabled}
      />
    </WithError>
  );
}

/** 打ち方の例。独自の属性の次元は、合う単位をここでは知らないので例を出さない（書き方はホバーの説明に出す） */
function vectorExample(dimension: string | null): string | undefined {
  if (dimension === "Length") return "0 0 50 mm";
  return dimension === null || dimension === "Dimensionless" ? "0 0 1" : undefined;
}

/** 3 成分のベクトル（`0 0 50 mm` のように打つ。Enter か欄を離れたときに確定。空では確定しない） */
function VectorField({ input, value, label, onCommit, disabled }: InputFieldProps<"vector">) {
  const t = useT().quantity;
  // 弾かれた文字列。打っている間に値が変わると欄は新しい値に戻るので、保存が通るか捨てるまで欄の下に残す
  const [rejected, setRejected] = useState<string | null>(null);
  // 捨てた回数。欄を作り直して、弾かれた文字列を保存済みの値に戻す（残すと、欄を離れるたびに送り直す）
  const [discards, setDiscards] = useState(0);
  const latest = useRef(0);
  const discard = () => {
    // 押すと欄が離れて送り直すことがある。その結果が後から届いても、捨てた通知を出し直さない
    latest.current++;
    setRejected(null);
    setDiscards((n) => n + 1);
  };
  const commit = async (text: string) => {
    const id = ++latest.current;
    const saved = await onCommit(text);
    // 続けて送ったときは、最後に送ったものの結果だけを出す
    if (id === latest.current) setRejected(saved ? null : text);
  };
  return (
    <span className="flex min-w-0 flex-col items-start">
      {keepsFrame(value) ? (
        <ShownValue value={value} reason={t.frame} />
      ) : (
        <WithError label={label}>
          <CommitInput
            key={discards}
            mono
            allowEmpty={false}
            className="w-48 max-w-full"
            label={label}
            title={input.dimension === "Dimensionless" ? t.vector.dimensionless : t.vector.quantity}
            placeholder={vectorExample(input.dimension)}
            value={value?.input_text ?? ""}
            onCommit={(text) => void commit(text)}
            disabled={disabled}
          />
        </WithError>
      )}
      {rejected && (
        <span className="flex items-center gap-1 text-[11px] text-neg-ink">
          <span className="select-text">{t.vector.notSaved(rejected)}</span>
          <Button size="sm" variant="ghost" onClick={discard}>
            {t.vector.discard}
          </Button>
        </span>
      )}
    </span>
  );
}

/** ノズルの表（押すと開く）。途中で座標系が書かれても打った行を失わないよう、直せない間も同じ部品のまま出す */
function NozzlesField({ value, label, onCommit, disabled }: InputFieldProps<"nozzles">) {
  return (
    <WithError label={label}>
      <NozzlesEditor value={value} label={label} onCommit={onCommit} disabled={disabled} />
    </WithError>
  );
}

/** 欄では直せない値（理由は値の型。ホバーで直し方を出す） */
function ReadOnlyField({ input, value }: InputFieldProps<"read_only">) {
  const t = useT().quantity;
  return <ShownValue value={value} reason={t.readOnly[input.reason]} />;
}

/** 量以外の入力の種類 → 欄の部品（種類を足すと、ここに足さない限り型エラーになる） */
export const INPUT_FIELDS: {
  [K in Exclude<AttrInput["kind"], "quantity">]: (p: InputFieldProps<K>) => ReactNode;
} = {
  choice: ChoiceField,
  reference: ReferenceField,
  text: TextField,
  vector: VectorField,
  nozzles: NozzlesField,
  read_only: ReadOnlyField,
};

/** 量以外の入力の種類 */
type OtherInput = Exclude<AttrInput, { kind: "quantity" }>;

/** 量以外の入力の欄（種類は `INPUT_FIELDS` の表で欄の部品に写す） */
export function InputField({
  input,
  ...rest
}: { input: OtherInput } & Omit<InputFieldProps<"text">, "input">) {
  // 表の関数の引数は種類ごとに違う（`input` だけが違う）ので、種類の和に合わせる。
  // 部品として描く（関数を直接呼ぶと、種類が変わったとき欄の hook の数が変わる）
  const Field = INPUT_FIELDS[input.kind] as ComponentType<{ input: OtherInput } & typeof rest>;
  return <Field input={input} {...rest} />;
}
