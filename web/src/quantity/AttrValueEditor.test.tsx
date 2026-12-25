import type { ReactElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it } from "vitest";
import type { AttrInput, AttributeDefView, PartRow, ValueView } from "@/api/types";
import { getT, setLang } from "@/i18n";
import { fixture } from "@/test/fixture";
import { changedChoice, INPUT_FIELDS, InputField } from "./AttrInputFields";
import { AttrValueEditor } from "./AttrValueEditor";

afterEach(() => setLang("ja"));

const part = fixture.parts[0] as PartRow;
const label = "RW_X.attr";

const view = (value: ValueView["value"], origin: ValueView["origin"] = "override"): ValueView => ({
  attr: "attr",
  value,
  display: "",
  origin,
  evidence: "datasheet",
  source: null,
  note: null,
  file: null,
  line: null,
});

const def = (input: AttrInput): AttributeDefView => ({
  ...(fixture.defs.attributes[0] as AttributeDefView),
  id: "attr",
  input,
});

const choices = [
  { value: "xenon", label: "キセノン", label_en: "Xenon" },
  { value: "krypton", label: "krypton", label_en: null },
];

/** 欄の HTML（表のセルとして描く。入力の種類で欄が決まるかを見る） */
function cell(input: AttrInput, value: ValueView | undefined) {
  return renderToStaticMarkup(
    <AttrValueEditor
      layout="cell"
      owner={{ ...part, paths: { attr: { "": label } } }}
      attr="attr"
      def={def(input)}
      value={value}
      onCommit={async () => true}
    />,
  );
}

describe("属性の値の欄（入力の種類ごと）", () => {
  it("選ぶ: 候補を選択肢にして今の値を選び、日英の表示名を出す", () => {
    const html = cell({ kind: "choice", choices }, view({ type: "enum", value: "xenon" }));
    expect(html).toContain("<select");
    expect(html).toContain('<option value="xenon" selected="">キセノン (xenon)</option>');
    expect(html).toContain('<option value="krypton">krypton</option>');
    setLang("en");
    expect(cell({ kind: "choice", choices }, view({ type: "enum", value: "xenon" }))).toContain(
      "Xenon (xenon)",
    );
  });

  it("選ぶ: 真偽は true / false の候補から選ぶ", () => {
    const html = cell(
      {
        kind: "choice",
        choices: ["true", "false"].map((value) => ({ value, label: value, label_en: null })),
      },
      view({ type: "bool", value: false }),
    );
    expect(html).toContain('<option value="false" selected="">false</option>');
  });

  it("未設定なら空の選択肢（未設定）を出し、今の値が候補に無くても見失わない", () => {
    const t = getT().quantity;
    expect(cell({ kind: "choice", choices }, undefined)).toContain(
      `<option value="" selected="">${t.unsetChoice}</option>`,
    );
    const stale = cell({ kind: "choice", choices }, view({ type: "enum", value: "argon" }));
    expect(stale).toContain('<option value="argon" selected="">argon</option>');
    expect(stale).not.toContain('value=""');
  });

  it("部品を選ぶ: 候補は API が絞って返したもの。無ければ選べず、足すコマンドを案内する", () => {
    const parts = [{ value: "XE_TANK", label: "Xenon tank", label_en: null }];
    const reference = (list: typeof parts): AttrInput => ({
      kind: "reference",
      what: "part",
      roles: ["propellant_tank"],
      choices: list,
      add_command: "fune part add <ID> --kind <kind>",
    });
    const html = cell(reference(parts), view({ type: "text", value: "XE_TANK" }));
    expect(html).toContain('<option value="XE_TANK" selected="">Xenon tank (XE_TANK)</option>');
    const none = cell(reference([]), undefined);
    expect(none).toContain("disabled");
    expect(none).toContain(getT().quantity.noCandidates);
    expect(none).toContain('title="fune part add &lt;ID&gt; --kind &lt;kind&gt;"');
    // 候補が無く、消えた部品の値だけが残っていても、欄は選べず案内を出す
    const gone = cell(reference([]), view({ type: "text", value: "GONE_TANK" }));
    expect(gone).toContain("disabled");
    expect(gone).toContain('title="fune part add &lt;ID&gt; --kind &lt;kind&gt;"');
  });

  it("量以外の欄は、種類ごとの部品として描く（関数として呼ばない）", () => {
    const el = InputField({
      input: { kind: "text" },
      value: undefined,
      label,
      onCommit: async () => true,
    }) as ReactElement;
    expect(el.type).toBe(INPUT_FIELDS.text);
  });

  it("打つ: 今の値の入った文字の欄", () => {
    const html = cell({ kind: "text" }, view({ type: "enum", value: "xenon" }));
    expect(html).toContain(`aria-label="${label}"`);
    expect(html).toContain('value="xenon"');
    expect(html).not.toContain("<select");
  });

  it("ベクトル: 書かれたままの文字列の入った欄。未設定なら空で、書き方の例を出す", () => {
    const input: AttrInput = { kind: "vector", dimension: "Length" };
    const value = view({
      type: "vector",
      x: 0,
      y: 0,
      z: 40,
      unit: "mm",
      si: [0, 0, 0.04],
      frame: null,
    });
    expect(cell(input, { ...value, input_text: "0 0 40 mm" })).toContain('value="0 0 40 mm"');
    expect(cell(input, undefined)).toContain('placeholder="0 0 50 mm"');
    expect(cell({ kind: "vector", dimension: "Dimensionless" }, undefined)).toContain(
      'placeholder="0 0 1"',
    );
    // 単位の要る次元に、単位の無い例を出さない
    expect(cell({ kind: "vector", dimension: "Force" }, undefined)).not.toContain("0 0 1");
  });

  it("ノズル: 今の値を出すボタン（押すと表が開く）", () => {
    const html = cell(
      { kind: "nozzles" },
      {
        ...view({ type: "nozzles", nozzles: [] }),
        input_text: "a: exhaust 0 0 -1",
      },
    );
    expect(html).toContain("<button");
    expect(html).toContain(`aria-label="${getT().quantity.edit(label)}"`);
  });

  it("座標系を書いたベクトルとノズル（API が入力の文字列を返さない）は、表示だけで理由を出す", () => {
    const vector = view({
      type: "vector",
      x: 0,
      y: 0,
      z: 1,
      unit: "",
      si: [0, 0, 1],
      frame: "part",
    });
    for (const html of [
      cell({ kind: "vector", dimension: null }, vector),
      cell({ kind: "nozzles" }, view({ type: "nozzles", nozzles: [] })),
    ]) {
      expect(html).toContain(getT().quantity.frame);
      expect(html).not.toContain("<input");
      expect(html).not.toContain("<button");
    }
  });

  it("量: 量の欄（今の表示のボタン）。直せない型は表示だけで、理由は型ごとの説明", () => {
    const quantity = cell({ kind: "quantity", dimension: "Mass", by_state: false }, undefined);
    expect(quantity).toContain(`aria-label="${getT().quantity.edit(label)}"`);
    const range = cell({ kind: "read_only", reason: "range" }, view({ type: "unset" }));
    expect(range).toContain(getT().quantity.readOnly.range);
    expect(range).not.toContain("<input");
    expect(range).not.toContain("<select");
  });

  it("定義の無い属性は表示だけ", () => {
    const html = renderToStaticMarkup(
      <AttrValueEditor
        layout="cell"
        owner={part}
        attr="zz"
        def={undefined}
        value={view({ type: "text", value: "abc" })}
        onCommit={async () => true}
      />,
    );
    expect(html).not.toContain("<input");
    expect(html).not.toContain("<select");
  });

  it("入力の種類の表は、量以外のすべての種類の欄を持つ", () => {
    expect(Object.keys(INPUT_FIELDS).sort()).toEqual([
      "choice",
      "nozzles",
      "read_only",
      "reference",
      "text",
      "vector",
    ]);
  });
});

describe("確定の送り方", () => {
  it("選び直したときだけ、選んだ文字列を送る（今と同じ値・空の選択肢には送らない）", () => {
    expect(changedChoice("xenon", "krypton")).toBe("krypton");
    expect(changedChoice("xenon", "xenon")).toBeNull();
    expect(changedChoice("xenon", "")).toBeNull();
    expect(changedChoice("", "xenon")).toBe("xenon");
  });
});
