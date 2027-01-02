import { describe, expect, it } from "vitest";
import { earthPhase } from "@/test/orbit-view";
import { revolutionAt, revolutionStarts, stepRevolution } from "./revolutions";

/** 長さが 100・200・300 s の周回と、途中で終わる 4 周目（600〜700 s） */
const STARTS = [0, 100, 300, 600];
const SPAN = 700;

describe("周回", () => {
  it("何周もする軌道だけに、周回の境がある", () => {
    expect(revolutionStarts(earthPhase)).toEqual([]);
    expect(revolutionStarts(undefined)).toEqual([]);
    const path = earthPhase.path;
    if (!path) throw new Error("the fixture has no path");
    const long = { ...earthPhase, path: { ...path, revolution_starts_s: STARTS } };
    expect(revolutionStarts(long)).toEqual(STARTS);
  });

  it("境の時刻で周回が 1 つ進む", () => {
    expect([0, 99, 100, 299, 300, 650].map((t) => revolutionAt(STARTS, t))).toEqual([
      0, 0, 1, 1, 2, 3,
    ]);
  });

  it("隣の周回の同じ所へ移る", () => {
    // 2 周目の半分（200 s）から、1 周目の半分と 3 周目の半分へ
    expect(stepRevolution(STARTS, SPAN, 200, -1)).toBe(50);
    expect(stepRevolution(STARTS, SPAN, 200, 1)).toBe(450);
    // 境からは境へ
    expect(stepRevolution(STARTS, SPAN, 300, -1)).toBe(100);
    // 途中で終わる周回は前の周回と同じ長さとみなすので、進んで戻ると元の時刻
    expect(stepRevolution(STARTS, SPAN, 330, 1)).toBe(630);
    expect(stepRevolution(STARTS, SPAN, 630, -1)).toBe(330);
  });

  it("期間の端で止まる", () => {
    expect(stepRevolution(STARTS, SPAN, 50, -1)).toBe(0);
    expect(stepRevolution(STARTS, SPAN, 590, 1)).toBe(SPAN);
    expect(stepRevolution(STARTS, SPAN, 650, 1)).toBe(SPAN);
  });
});
