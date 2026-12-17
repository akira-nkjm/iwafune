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
});
