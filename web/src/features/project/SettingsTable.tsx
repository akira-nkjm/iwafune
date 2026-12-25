import { type FieldEdit, useSettingEdit } from "@/api/field-edit";
import { useUnsetText } from "@/api/ops";
import type { SettingView } from "@/api/types";
import { useT } from "@/i18n";
import { Empty } from "@/kit/feedback/Empty";
import { CommitInput } from "@/kit/forms/CommitInput";
import { choiceLabel } from "@/kit/forms/choice-label";
import { NativeSelect } from "@/kit/forms/NativeSelect";
import { Switch } from "@/kit/selection/Switch";
import { DataTable } from "@/kit/table/DataTable";
import { Td } from "@/kit/table/Td";
import { Th } from "@/kit/table/Th";
import { useFieldError } from "@/lib/field-errors";
import { EditableQuantity } from "@/quantity/EditableQuantity";
import { numbersInputText, quantityInputText, vectorInputText } from "@/quantity/format";

/** 表の 1 行（設計の設定 `SettingView` と、フェーズの上書きの欄が同じ形で渡せる）。`key` は欄のパスで、書き込みにそのまま使う */
export type SettingRow = Pick<
  SettingView,
  "key" | "field" | "value" | "display" | "file" | "choices"
>;

/**
 * API が選択肢を返した欄（軌道の `source`・`maneuver`、打ち上げ条件の `configuration`）の選択（見た目だけ）。
 * 空の選択肢は「未設定」で、`onClear` があれば設定を消す（なければ何もしない）。保存してある値が選択肢に無いときは、
 * 設計にないと添えて選択肢に残す（選び直せば直る）。
 */
export function ChoiceSelect({
  row,
  none,
  unknown,
  onPick,
  onClear,
}: {
  row: SettingRow;
  /** 空の選択肢の文言 */
  none: string;
  /** 選択肢に無い保存値の見せ方 */
  unknown: (value: string) => string;
  onPick: (value: string) => void;
  onClear?: () => void;
}) {
  const current = row.value.type === "text" || row.value.type === "enum" ? row.value.value : "";
  const options = row.choices.map((c) => ({ value: c.value, label: choiceLabel(c) }));
  if (current && !row.choices.some((c) => c.value === current))
    options.push({ value: current, label: unknown(current) });
  return (
    <NativeSelect
      aria-label={row.key}
      value={current}
      placeholder={none}
      options={options}
      onChange={(e) => (e.target.value ? onPick(e.target.value) : onClear?.())}
      className="max-w-72"
    />
  );
}

/** 設計の設定の選択の欄: 選ぶと `fune set`、空にすると `fune setting unset` と同じ Op を送る。書き先が別（フェーズの上書き）なら選ぶだけ */
function ChoiceCell({
  row,
  onPick,
  clearable,
}: {
  row: SettingRow;
  onPick: (value: string) => void;
  clearable: boolean;
}) {
  const t = useT();
  const unset = useUnsetText();
  return (
    <ChoiceSelect
      row={row}
      none={t.project.unset}
      unknown={t.project.choiceUnknown}
      onPick={onPick}
      onClear={
        clearable
          ? () => unset.mutate({ path: row.key, summary: t.project.unsetSummary(row.key) })
          : undefined
      }
    />
  );
}

/**
 * まだ書かれていない欄: 打った文字列をそのまま送る（量・ベクトル（`1 0 0 km`）・日時・名前のどれかは service が欄から決め、
 * 読めなければ理由をこの欄の下に出す）。値の型を Web が決めないので、量の入力欄は使わない。
 */
function UnsetCell({
  row,
  value = "",
  onCommit,
}: {
  row: SettingRow;
  /** 書かれている値の入力用の文字列（書かれていなければ空） */
  value?: string;
  onCommit: (text: string) => void;
}) {
  const error = useFieldError(row.key);
  return (
    <span className="inline-flex min-w-0 flex-col">
      <CommitInput
        label={row.key}
        value={value}
        placeholder="—"
        onCommit={onCommit}
        className="w-44"
      />
      {error && <span className="px-1 text-[11px] text-neg-ink">{error}</span>}
    </span>
  );
}

/**
 * 設定（`conditions/`・`analysis/`・`budget/` の値）の表。セルで直接編集し、打った文字列をそのまま送る
 * （値の型は `fune set` と同じく service が決める）。量は入力欄が /units/parse で検査する。
 */
export function SettingsTable({
  settings,
  empty,
  grouped = false,
  edit,
}: {
  settings: SettingRow[];
  empty?: string;
  /** 1 つのまとまり（API の `group`）だけの表で、枠の見出しで分かるとき: キーはファイル内のキー（`field`）だけにし、ファイルの列を出さない */
  grouped?: boolean;
  /** 書き先（省略は設計の設定。フェーズの上書きなら `usePhaseFieldEdit`） */
  edit?: FieldEdit;
}) {
  const t = useT();
  const own = useSettingEdit();
  const set = (edit ?? own).set;
  if (settings.length === 0) return <Empty>{empty ?? t.project.noSettings}</Empty>;
  return (
    <DataTable
      compact
      head={
        <>
          <Th>{t.project.key}</Th>
          <Th>{t.project.value}</Th>
          {!grouped && <Th>{t.project.file}</Th>}
        </>
      }
    >
      {settings.map((s) => {
        const v = s.value;
        return (
          <tr key={s.key} className="hover:bg-panel-2/60">
            <Td mono breakAnywhere className="text-ink-2">
              {grouped ? s.field : s.key}
            </Td>
            <Td>
              {v.type === "scalar" ? (
                <EditableQuantity
                  display={s.display ?? "—"}
                  initial={quantityInputText(v.nominal)}
                  dimension={v.nominal.dimension}
                  label={s.key}
                  onCommit={(t) => set(s.key, t)}
                />
              ) : s.choices.length > 0 ? (
                <ChoiceCell
                  row={s}
                  onPick={(value) => set(s.key, value)}
                  clearable={edit === undefined}
                />
              ) : v.type === "unset" ? (
                <UnsetCell row={s} onCommit={(t) => set(s.key, t)} />
              ) : v.type === "vector" || v.type === "quat" ? (
                // 保存済みのベクトル・クォータニオンも、書かれたままの数値と単位で直せる（読むのは service）
                <UnsetCell
                  row={s}
                  value={
                    v.type === "vector"
                      ? vectorInputText(v)
                      : numbersInputText([v.w, v.x, v.y, v.z])
                  }
                  onCommit={(t) => set(s.key, t)}
                />
              ) : v.type === "bool" ? (
                <Switch
                  aria-label={s.key}
                  value={v.value}
                  onChange={(next) => set(s.key, String(next))}
                />
              ) : v.type === "text" || v.type === "enum" ? (
                <>
                  <CommitInput
                    label={s.key}
                    value={v.value}
                    onCommit={(text) => set(s.key, text)}
                    className="max-w-72"
                  />
                  {s.display && s.display !== v.value && (
                    <div className="mt-0.5 text-ink-3 text-xs">{s.display}</div>
                  )}
                </>
              ) : (
                <span className="font-mono text-[12px]">{s.display ?? "—"}</span>
              )}
            </Td>
            {!grouped && (
              <Td mono breakAnywhere className="text-ink-4">
                {s.file ?? "—"}
              </Td>
            )}
          </tr>
        );
      })}
    </DataTable>
  );
}
