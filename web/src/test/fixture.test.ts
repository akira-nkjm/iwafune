import { describe, expect, it } from "vitest";
import { fixture } from "./fixture";

describe("テストデータ（fixture）の量", () => {
  it("RW_X の max_momentum（18 mN*m*s）の SI 値は 0.018 N*m*s", () => {
    const data = fixture.parts.find((p) => p.id === "RW_X")?.values.max_momentum?.value;
    if (data?.type !== "scalar") throw new Error("scalar ではありません");
    expect(data.nominal.display).toContain("18");
    expect(data.nominal.si).toBeCloseTo(0.018, 12);
  });
});
