import { describe, expect, it } from "vitest";
import type { DesignView, ViewNodePos } from "@/api/types";
import { fixture } from "@/test/fixture";
import {
  currentMoves,
  finished,
  type SentMove,
  samePos,
  savedLayout,
  savedView,
  sizeToSend,
  withMoves,
} from "./saved";

it("views を返さない（古い）サーバーの設計でも、保存された図は無いものとして読む", () => {
  const old = { ...fixture, views: undefined } as unknown as DesignView;
  expect(savedView(old, "diagram")).toBeUndefined();
  expect(savedView(undefined, "diagram")).toBeUndefined();
  expect(savedLayout(old, "diagram").size).toBe(0);
});

it("位置と大きさがすべて同じときだけ、同じ位置とみなす", () => {
  const row: ViewNodePos = { id: "bus", x: 10, y: 20, w: null, h: null };
  expect(samePos(undefined, undefined)).toBe(true);
  expect(samePos(row, undefined)).toBe(false);
  expect(samePos(row, { ...row })).toBe(true);
  expect(samePos(row, { ...row, x: 30 })).toBe(false);
  expect(samePos(row, { ...row, w: 300 })).toBe(false);
});

describe("位置と一緒に送る大きさ", () => {
  const row = (w: number | null, h = w): ViewNodePos => ({ id: "bus", x: 0, y: 0, w, h });
  const drawn = { width: 304, height: 198 };

  it("描いている大きさを送る。たたんだカードは、開いたときの大きさを変えない", () => {
    expect(sizeToSend(drawn, false, undefined, undefined)).toEqual({ w: 300, h: 200 });
    expect(sizeToSend(drawn, false, row(500), row(500))).toEqual({ w: 300, h: 200 });
    expect(sizeToSend(drawn, true, row(500), row(500))).toEqual({ w: 500, h: 500 });
    expect(sizeToSend(drawn, true, undefined, undefined)).toEqual({ w: null, h: null });
  });

  it("送った大きさを読み直していなければ、読んだ設計の大きさのままにする", () => {
    for (const folded of [true, false]) {
      expect(sizeToSend(drawn, folded, row(500), row(700))).toEqual({ w: 500, h: 500 });
      expect(sizeToSend(drawn, folded, undefined, row(700))).toEqual({ w: null, h: null });
    }
  });
});

describe("送った移動", () => {
  const at = (x: number): ViewNodePos => ({ id: "bus", x, y: 0, w: null, h: null });
  const stored = new Map([["bus", at(0)]]);
  const move = (revision: string, x: number): SentMove => ({
    revision,
    nodes: [at(x)],
    saving: true,
  });
  const drawn = (moves: SentMove[], revision: string) =>
    withMoves(stored, moves, revision).get("bus")?.x;

  it("設計を読み直すまで、最後に送った位置を描く", () => {
    expect(drawn([], "r1")).toBe(0);
    expect(drawn([move("r1", 50), move("r1", 90)], "r1")).toBe(90);
  });

  it("重ねる移動が無ければ保存された位置をそのまま返す（移動の後始末だけで描き直さない）", () => {
    expect(withMoves(stored, [], "r1")).toBe(stored);
    expect(withMoves(stored, [move("r1", 50)], "r2")).toBe(stored);
  });

  it("別のカードを続けて動かしても、先に動かしたカードの位置を残す", () => {
    const rack = { ...at(70), id: "rack" };
    const both = withMoves(stored, [move("r1", 50), { ...move("r1", 0), nodes: [rack] }], "r1");
    expect([both.get("bus")?.x, both.get("rack")?.x]).toEqual([50, 70]);
  });

  it("あとの移動が弾かれたら、まだ読み直していない前の移動の位置に戻る", () => {
    const [a, b] = [move("r1", 50), move("r1", 90)];
    expect(drawn(finished([a, b], b, false), "r1")).toBe(50);
  });

  it("保存できたら、読み直すまで描くが、もう保存の最中とはみなさない（読み直しに失敗しても、次の移動を止めない）", () => {
    const [a, b] = [move("r1", 50), move("r1", 90)];
    const left = finished([a, b], a, true);
    expect(left.map((m) => m.saving)).toEqual([false, true]);
    expect(drawn(finished(left, b, true), "r1")).toBe(90);
  });

  it("設計の revision が変わったら、保存された位置に従う", () => {
    expect(drawn([move("r1", 50)], "r2")).toBe(0);
    const [old, now] = [move("r1", 50), move("r2", 90)];
    expect(currentMoves([old, now], "r2")).toEqual([now]);
  });
});
