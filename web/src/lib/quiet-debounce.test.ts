import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { quietDelay, scheduleSettle } from "./quiet-debounce";
import { isTextEntry, markTyped, msSinceTyped, resetTypingClock } from "./typing-clock";

describe("quietDelay", () => {
  it("最後の打鍵から ms たつまで待ち、打っていなければ待たない", () => {
    expect(quietDelay(250, 0)).toBe(250);
    expect(quietDelay(250, 100)).toBe(150);
    expect(quietDelay(250, 250)).toBe(0);
    expect(quietDelay(250, Number.POSITIVE_INFINITY)).toBe(0);
  });
});

describe("scheduleSettle（問い合わせを待たせるのは打鍵の途中だけ）", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(1_000_000);
    resetTypingClock();
  });
  afterEach(() => {
    vi.useRealTimers();
    resetTypingClock();
  });

  const run = (ms: number) => {
    const settle = vi.fn();
    const cancel = scheduleSettle(settle, ms, () => msSinceTyped());
    return { settle, cancel };
  };

  it("打鍵の無い変更（選択肢・チェック）はすぐ通す", () => {
    const { settle } = run(250);
    expect(settle).toHaveBeenCalledTimes(1);
  });

  it("打っている間は待ち、最後の打鍵から ms たってから 1 回だけ通す", () => {
    markTyped();
    const { settle } = run(250);
    vi.advanceTimersByTime(249);
    expect(settle).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(settle).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(1000);
    expect(settle).toHaveBeenCalledTimes(1);
  });

  it("待つ間にまた打たれたら、その打鍵からあらためて ms 待つ（打鍵ごとには通さない）", () => {
    markTyped();
    const { settle } = run(250);
    vi.advanceTimersByTime(200);
    markTyped();
    vi.advanceTimersByTime(200);
    expect(settle).not.toHaveBeenCalled();
    vi.advanceTimersByTime(50);
    expect(settle).toHaveBeenCalledTimes(1);
  });

  it("打った文字から作った値の次の段は、待ちを重ねない（合わせて ms ですむ）", () => {
    markTyped();
    // 1 段目（文字 → Op）が ms 待って値を出す
    const second = vi.fn();
    scheduleSettle(
      () => {
        // 2 段目（Op → dry_run）はその時点で予約する
        scheduleSettle(second, 250, () => msSinceTyped());
      },
      250,
      () => msSinceTyped(),
    );
    vi.advanceTimersByTime(250);
    expect(second).toHaveBeenCalledTimes(1);
  });

  it("取り消すと通さない", () => {
    markTyped();
    const { settle, cancel } = run(250);
    cancel();
    vi.advanceTimersByTime(1000);
    expect(settle).not.toHaveBeenCalled();
  });
});

describe("isTextEntry", () => {
  it("文字を打つ欄だけ（選択肢・チェック・ボタンは打鍵ではない）", () => {
    expect(isTextEntry({ tagName: "INPUT", type: "text" })).toBe(true);
    expect(isTextEntry({ tagName: "INPUT", type: "number" })).toBe(true);
    expect(isTextEntry({ tagName: "TEXTAREA" })).toBe(true);
    expect(isTextEntry({ tagName: "DIV", isContentEditable: true })).toBe(true);
    expect(isTextEntry({ tagName: "INPUT", type: "checkbox" })).toBe(false);
    expect(isTextEntry({ tagName: "BUTTON" })).toBe(false);
    expect(isTextEntry({ tagName: "SELECT" })).toBe(false);
    expect(isTextEntry(null)).toBe(false);
  });
});
