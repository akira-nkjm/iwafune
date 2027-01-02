import { describe, expect, it } from "vitest";
import { earthPhase, orbitViewFixture } from "@/test/orbit-view";
import { defaultSpan, drawnSpans, drawnWindow, eclipseBands, eclipsesWithin } from "./drawn-span";
import { trackLayers } from "./viewer-data";

const DAY = 86_400;

/** 1 周 `period` 秒の軌道を `turns` 周する 1 回限りの区間 */
function many(turns: number, period: number) {
  if (!earthPhase.path) throw new Error("the fixture has no path");
  const starts = Array.from({ length: Math.ceil(turns) }, (_, i) => i * period);
  return {
    ...earthPhase,
    path: {
      ...earthPhase.path,
      repeats: false,
      span_s: turns * period,
      revolution_starts_s: starts,
    },
  };
}

describe("描く期間", () => {
  it("期間の全体より短い長さだけを選べる。繰り返す軌道には選択が無い", () => {
    expect(drawnSpans(undefined)).toEqual([]);
    expect(drawnSpans(earthPhase)).toEqual([]);
    expect(drawnSpans(many(0.5, DAY))).toEqual([]);
    expect(drawnSpans(many(3.5, DAY))).toEqual(["all", "one"]);
    expect(drawnSpans(many(40, DAY))).toEqual(["all", "five", "one", "month"]);
  });

  it("20 周を超える軌道の初めは 5 周、ほかは全体", () => {
    expect(defaultSpan(many(20, DAY))).toBe("all");
    expect(defaultSpan(many(20.5, DAY))).toBe("five");
    expect(defaultSpan(earthPhase)).toBe("all");
  });

  it("時刻を中心に動き、端の近くでも長さを保つ", () => {
    const phase = many(40, DAY);
    const w = (t: number) => {
      const r = drawnWindow("five", phase, t * DAY);
      return r && [r.from / DAY, r.to / DAY];
    };
    expect(drawnWindow("all", phase, 0)).toBeNull();
    expect(w(0)).toEqual([0, 5]);
    expect(w(1)).toEqual([0, 5]);
    expect(w(20)).toEqual([17.5, 22.5]);
    expect(w(39.9)).toEqual([35, 40]);
    const month = drawnWindow("month", phase, 38 * DAY);
    expect(month).toEqual({ from: 10 * DAY, to: 40 * DAY });
  });

  it("周回の長さが変わる軌道でも、同じ数だけ回る", () => {
    const base = many(4, 100);
    const phase = {
      ...base,
      path: { ...base.path, span_s: 1000, revolution_starts_s: [0, 100, 300, 600] },
    };
    // 2 周目の真ん中（200 s）を中心にした 1 周: 1 周目の終わり（100 s）から 2 周目の終わり（300 s）
    expect(drawnWindow("one", phase, 200)).toEqual({ from: 100, to: 300 });
    // 3 周目の始め（300 s）: 2 周目の半分から 3 周目の半分
    expect(drawnWindow("one", phase, 300)).toEqual({ from: 200, to: 450 });
  });
});

describe("範囲での切り出し", () => {
  const [eclipse] = orbitViewFixture.eclipses;
  if (!eclipse) throw new Error("the fixture has no eclipse");
  const at = (start_s: number, end_s: number) => ({ ...eclipse, phase: 0, start_s, end_s });

  it("蝕を範囲の端で切り、外の蝕を除く", () => {
    const cut = eclipsesWithin([at(0, 10), at(20, 40), at(50, 60)], { from: 5, to: 30 });
    expect(cut.map((e) => [e.start_s, e.end_s])).toEqual([
      [5, 10],
      [20, 30],
    ]);
  });

  it("帯は期間に対する比で、細かい隙間はまとめる", () => {
    const list = [at(0, 100), at(100.1, 200), at(500, 600)];
    expect(eclipseBands(list, 0, (e) => e.kind === eclipse.kind, 1000)).toEqual([
      [0, 0.2],
      [0.5, 0.6],
    ]);
    expect(eclipseBands(list, 1, (e) => e.kind === eclipse.kind, 1000)).toEqual([]);
  });

  it("地上軌跡も、軌跡・蝕・可視を同じ範囲で切り、全体は淡い軌跡だけを残す", () => {
    const within = { from: 500, to: 1500 };
    const [pale, front, ...rest] = trackLayers(orbitViewFixture, [0], true, 0, within);
    expect(rest).toEqual([]);
    expect(pale).toMatchObject({ outside: true, eclipses: [], visibility: [] });
    expect(pale?.segments).toEqual(orbitViewFixture.phases[0]?.ground_track?.segments);
    // 500 s は 100°E と 150°E の真ん中。可視（1400〜1800 s）は 1500 s で切れる
    expect(front?.segments).toEqual([
      [
        [125, 10],
        [150, 20],
        [180, 30],
      ],
    ]);
    const [visible] = front?.visibility[0]?.segments ?? [];
    expect(visible).toHaveLength(2);
    expect(visible?.[1]).toEqual([180, 30]);
  });
});
