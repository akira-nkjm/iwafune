import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import { byLabel, fire } from "@/test/elements";
import { ChoiceSelect, type SettingRow } from "./SettingsTable";

/** 選択肢のある設定の行（値は `value`。null なら書かれていない） */
function row(value: string | null): SettingRow {
  return {
    key: "conditions.some.reference",
    field: "reference",
    value: value === null ? { type: "unset" } : { type: "text", value },
    display: value,
    file: null,
    choices: [
      { value: "A", label: "A", label_en: null },
      { value: "B", label: "Second", label_en: null },
    ],
  };
}

function setup(value: string | null, clearable = true) {
  const onPick = vi.fn();
  const onClear = vi.fn();
  const element = ChoiceSelect({
    row: row(value),
    none: "未設定",
    unknown: (v) => `${v}（設計にありません）`,
    onPick,
    onClear: clearable ? onClear : undefined,
  });
  return { element, onPick, onClear, html: renderToStaticMarkup(element) };
}

const change = (element: ReturnType<typeof setup>["element"], value: string) =>
  fire(byLabel(element, "conditions.some.reference"), "onChange", { target: { value } });

describe("選択肢のある設定の欄", () => {
  it("選択肢と空の選択肢（未設定）を出す", () => {
    const { html } = setup(null);
    expect(html).toContain('<option value="" selected="">未設定</option>');
    expect(html).toContain('<option value="B">Second (B)</option>');
  });

  it("選んだ値を渡す", () => {
    const { element, onPick, onClear } = setup(null);
    change(element, "B");
    expect(onPick).toHaveBeenCalledWith("B");
    expect(onClear).not.toHaveBeenCalled();
  });

  it("空の選択肢を選ぶと設定を消す", () => {
    const { element, onPick, onClear } = setup("A");
    change(element, "");
    expect(onClear).toHaveBeenCalledOnce();
    expect(onPick).not.toHaveBeenCalled();
  });

  it("消せない書き先では、空の選択肢は何もしない", () => {
    const { element, onPick } = setup("A", false);
    change(element, "");
    expect(onPick).not.toHaveBeenCalled();
  });

  it("選択肢にない保存値は、設計にないと添えて残し、選び直せる", () => {
    const { element, onPick, html } = setup("GONE");
    expect(html).toContain('<option value="GONE" selected="">GONE（設計にありません）</option>');
    change(element, "A");
    expect(onPick).toHaveBeenCalledWith("A");
  });
});
