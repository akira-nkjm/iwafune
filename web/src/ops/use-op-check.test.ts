import { describe, expect, it } from "vitest";
import type { Op } from "@/api/types";
import { contentKey } from "@/lib/use-debounced";
import { opCheckOk, opsSettled } from "./use-op-check";

const op = (id: string): Op[] => [{ op: "remove_part", id }];

describe("確定は最後に打った値で検査した結果だけで行う", () => {
  it("待っている古い値の検査結果では確定できない（打った直後に適用を押しても古い値は通らない）", () => {
    // 打ち終わる前: 待った値は 1 つ前、今の値は打ち足したあと
    expect(opsSettled(op("E2E_CO"), op("E2E_COMPONENT"))).toBe(false);
    expect(opsSettled(null, op("E2E_COMPONENT"))).toBe(false);
  });

  it("待った値が今の値に追いつけば確定できる。作り直した配列でも中身が同じなら同じ", () => {
    expect(opsSettled(op("A"), op("A"))).toBe(true);
    expect(opsSettled(null, null)).toBe(true);
  });
});

describe("待つ値の変わったかどうかは中身で見る", () => {
  it("描くたびに作り直す配列は、中身が同じなら変わっていない（参照で比べると通す処理が無限に回る）", () => {
    expect(contentKey(op("A"))).toBe(contentKey(op("A")));
    expect(contentKey(op("A"))).not.toBe(contentKey(op("B")));
    expect(contentKey(null)).toBe(contentKey(null));
    expect(contentKey("abc")).toBe("abc");
  });
});

describe("確定してよいかは、前の ops の結果（プレースホルダー）では決めない", () => {
  const ready = { ops: op("A"), settled: true, fetching: false, placeholder: false, hasData: true };
  it("検査が済んだ結果なら確定できる", () => {
    expect(opCheckOk(ready)).toBe(true);
  });
  it("オフラインで問い合わせが待ちのまま前の結果を出している間は確定できない", () => {
    expect(opCheckOk({ ...ready, placeholder: true })).toBe(false);
  });
  it("ops が空・検査中・結果なしでも確定できない", () => {
    expect(opCheckOk({ ...ready, ops: [] })).toBe(false);
    expect(opCheckOk({ ...ready, fetching: true })).toBe(false);
    expect(opCheckOk({ ...ready, hasData: false })).toBe(false);
  });
});
