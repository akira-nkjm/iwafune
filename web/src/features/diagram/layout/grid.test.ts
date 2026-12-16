import { describe, expect, it } from "vitest";
import { besideOrBelow } from "./grid";

describe("線の無い枠の置き場", () => {
  it("線のある図が空なら、先頭に余白を足さない（全体は枠だけの大きさ）", () => {
    const r = besideOrBelow({ width: 0, height: 0 }, [{ width: 100, height: 50 }]);
    expect({ width: r.width, height: r.height }).toEqual({ width: 100, height: 50 });
  });
});
