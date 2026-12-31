import { describe, expect, it } from "vitest";
import { advance, defaultRate, sampledState, sliderStep, startTime } from "./use-playback";

describe("再生の進め方", () => {
  const span = 4000;

  it("×1 は実時間で、速さは倍率に比例する", () => {
    expect(advance(0, 0.05, { span, rate: 1, repeats: true })).toEqual({ t: 0.05, ended: false });
    expect(advance(0, 0.05, { span, rate: 300, repeats: true }).t).toBeCloseTo(15, 9);
  });

  it("周期的な軌道は終わりで先頭に戻り、1 回限りの軌道は端で止まる", () => {
    const near = span - 10;
    const wrap = advance(near, 0.1, { span, rate: 1000, repeats: true });
    expect(wrap.ended).toBe(false);
    expect(wrap.t).toBeCloseTo(90, 9);
    expect(advance(near, 0.1, { span, rate: 1000, repeats: false })).toEqual({
      t: span,
      ended: true,
    });
  });

  it("1 フレームの実時間は上限で切る（タブを離れて戻ったときに飛ばない）", () => {
    const long = advance(0, 30, { span, rate: 1, repeats: true });
    const capped = advance(0, 0.1, { span, rate: 1, repeats: true });
    expect(long.t).toBe(capped.t);
  });

  it("時刻の幅が 0 なら進まない", () => {
    expect(advance(5, 0.1, { span: 0, rate: 1, repeats: true })).toEqual({ t: 0, ended: true });
  });
});

describe("初めの速さとスライダーの刻み", () => {
  const DAY = 86_400;

  it("1 周が約 25 秒になる倍率に、比で最も近い選択肢を選ぶ", () => {
    // 低軌道の 1 周 95 分: 5700 / 25 = 228 → ×300
    expect(defaultRate(5700, 5700)).toBe(300);
    // 1 周 8.1 日で 4 年: 8.1 × 86400 / 25 = 27994 → ×30,000（期間の長さによらない）
    expect(defaultRate(1461 * DAY, 8.1 * DAY)).toBe(30_000);
  });

  it("1 周に満たない軌道は期間の全体から選び、期間が無ければ実時間", () => {
    // 300 日の巡航: 300 × 86400 / 25 = 1036800 → ×1,000,000
    expect(defaultRate(300 * DAY, null)).toBe(1_000_000);
    expect(defaultRate(0, null)).toBe(1);
  });

  it("刻みは期間の 1/1000。何周もする軌道では 1 周の 1/100 より粗くしない", () => {
    expect(sliderStep(5700, 5700)).toBeCloseTo(5.7, 9);
    expect(sliderStep(1000 * DAY, null)).toBeCloseTo(DAY, 6);
    expect(sliderStep(1800 * DAY, 10 * DAY)).toBeCloseTo(DAY / 10, 6);
  });
});

describe("再生の開始", () => {
  it("終端で止まっていた 1 回限りの軌道は、再生を始めるとき先頭から。周期的な軌道と途中からはそのまま", () => {
    expect(startTime(4000, 4000, false)).toBe(0);
    expect(startTime(4000, 4000, true)).toBe(4000);
    expect(startTime(1500, 4000, false)).toBe(1500);
  });
});

describe("読み出しの時刻の間引き", () => {
  it("再生を始めた瞬間に今の時刻へ更新する（止まっている間に動かした時刻の古い値を出さない）", () => {
    const stopped = { active: false, shown: 100 };
    const started = sampledState(stopped, 2500, true);
    expect(started).toEqual({ active: true, shown: 2500 });
    // 再生中は変えない（間引きの更新は呼び手の間隔で）。変わらなければ同じ値を返す
    expect(sampledState(started, 3000, true)).toBe(started);
    expect(sampledState(started, 3000, false)).toEqual({ active: false, shown: 2500 });
  });
});
