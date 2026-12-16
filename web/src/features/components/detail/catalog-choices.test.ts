import { describe, expect, it } from "vitest";
import { catalogChoices } from "./catalog-choices";

describe("カタログの選択欄", () => {
  it("候補が 1 件でも、今のカタログと違えば選べる", () => {
    expect(catalogChoices({ candidates: ["lab/b"], catalog: "lab/a" }).selectable).toBe(true);
    expect(catalogChoices({ candidates: ["lab/b"], catalog: null }).selectable).toBe(true);
  });
  it("候補が今のカタログだけ（または無し）なら選べない", () => {
    expect(catalogChoices({ candidates: ["lab/a"], catalog: "lab/a" }).selectable).toBe(false);
    expect(catalogChoices({ candidates: [], catalog: "lab/a" })).toEqual({
      candidates: ["lab/a"],
      selectable: false,
    });
    expect(catalogChoices({ candidates: [], catalog: null }).selectable).toBe(false);
  });
});
