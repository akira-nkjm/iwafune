import { describe, expect, it } from "vitest";
import type { AttributeDefView } from "@/api/types";
import { unitsText } from "./AttributesTab";

const base = { units: [], dimension: null } as unknown as AttributeDefView;

describe("属性の許可単位の表示", () => {
  it("単位を持たない属性（次元なし）は「—」で、全単位の注記を出さない", () => {
    expect(unitsText({ ...base, dimension: null, units: [] }, "（次元の全単位）")).toBe("—");
  });
  it("次元があって許可単位が空なら全単位、あればその一覧", () => {
    expect(unitsText({ ...base, dimension: "Length", units: [] }, "（次元の全単位）")).toBe(
      "（次元の全単位）",
    );
    expect(unitsText({ ...base, dimension: "Length", units: ["m", "mm"] }, "all")).toBe("m, mm");
  });
});
