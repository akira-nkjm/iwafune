import { QueryClient } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";
import { invalidateAfterDataFetch } from "./data";
import { keys } from "./keys";

describe("外部データの取得後の再読み込み", () => {
  it("解析のほか、適合表と、取得前の暦で作ったケースの Op も読み直す", () => {
    const qc = new QueryClient();
    const stale = [
      keys.analysis("power.mode_load", null),
      keys.compliance,
      keys.eclipseCaseOp("rev", "{}"),
      keys.geometryCaseOps("rev", "{}"),
    ];
    for (const k of stale) qc.setQueryData(k, 1);
    const kept = ["units", "parse"] as const;
    qc.setQueryData(kept, 1);
    invalidateAfterDataFetch(qc);
    for (const k of stale) expect(qc.getQueryState(k)?.isInvalidated, JSON.stringify(k)).toBe(true);
    expect(qc.getQueryState(kept)?.isInvalidated).toBe(false);
  });
});
