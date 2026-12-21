import { describe, expect, it } from "vitest";
import { emptyRequirementText, requirementCommand } from "./requirement-form";

describe("要求の欄 → fune requirement add|set の引数", () => {
  it("ID が空なら送らず、打った文字列は読まずにそのまま渡す", () => {
    expect(requirementCommand(emptyRequirementText(), true)).toBeNull();
    const text = {
      ...emptyRequirementText(),
      id: "R_MASS",
      statement: "Mass",
      quantity: "Mass",
      value: "12 kg",
      cases: "a,b",
    };
    expect(requirementCommand(text, true)).toEqual({ command: "requirement_add", ...text });
    expect(requirementCommand(text, false)?.command).toBe("requirement_set");
  });

  it("種別を変えたら、その種別の欄に出ない値は送らない（見えない欄が検査エラーにならないように）", () => {
    const base = {
      ...emptyRequirementText(),
      id: "R_T",
      statement: "T",
      quantity: "Temperature",
      min: "0 degC",
      max: "40 degC",
      value: "12 degC",
      tolerance: "1 K",
      min_from: '{"source":"s"}',
      value_from: '{"source":"v"}',
    };
    const sent = (kind: string) => {
      const c = requirementCommand({ ...base, kind }, false);
      if (c?.command !== "requirement_set") throw new Error("not a set");
      return [c.min, c.max, c.value, c.tolerance, c.min_from, c.value_from];
    };
    expect(sent("range")).toEqual([
      "0 degC",
      "40 degC",
      undefined,
      undefined,
      '{"source":"s"}',
      undefined,
    ]);
    expect(sent("at_most")).toEqual([
      undefined,
      undefined,
      "12 degC",
      undefined,
      undefined,
      '{"source":"v"}',
    ]);
    expect(sent("equal")).toEqual([
      undefined,
      undefined,
      "12 degC",
      "1 K",
      undefined,
      '{"source":"v"}',
    ]);
  });

  it("値の欄を空にしたら、その出典も送らない（値のない出典は service が誤りとして拒否する）", () => {
    const base = {
      ...emptyRequirementText(),
      id: "R_T",
      statement: "T",
      quantity: "Temperature",
      value: "12 degC",
      value_from: '{"source":"v"}',
      tolerance: "1 K",
      tolerance_from: '{"source":"t"}',
      min: "0 degC",
      min_from: '{"source":"a"}',
      max: "40 degC",
      max_from: '{"source":"b"}',
    };
    const sent = (patch: object, kind: string) => {
      const c = requirementCommand({ ...base, ...patch, kind }, false);
      if (c?.command !== "requirement_set") throw new Error("not a set");
      return c;
    };
    // 許容幅を空にしても、値と値の出典は残る
    const equal = sent({ tolerance: "  " }, "equal");
    expect(equal.tolerance_from).toBeUndefined();
    expect(equal.value_from).toBe('{"source":"v"}');
    // 許容幅が残っていれば出典も残る
    expect(sent({}, "equal").tolerance_from).toBe('{"source":"t"}');
    // 値・下限・上限も同じ
    expect(sent({ value: "" }, "at_most").value_from).toBeUndefined();
    const range = sent({ min: "", max: "" }, "range");
    expect([range.min_from, range.max_from]).toEqual([undefined, undefined]);
  });
});
