import { describe, expect, it } from "vitest";
import { beginPlayback } from "./use-playback";

describe("beginPlayback（再生を始めるときの時刻）", () => {
  it("終端から再生を始めたら、先頭の時刻を React の状態にも反映する（再描画で終端へ戻らない）", () => {
    const latest = { current: 4000 };
    const set: number[] = [];
    beginPlayback(latest, { span: 4000, repeats: false }, (t) => set.push(t));
    expect(latest.current).toBe(0);
    expect(set).toEqual([0]);
  });
  it("終端でなければ、時刻はそのまま（状態は更新しない）", () => {
    const latest = { current: 1500 };
    const set: number[] = [];
    beginPlayback(latest, { span: 4000, repeats: false }, (t) => set.push(t));
    expect(latest.current).toBe(1500);
    expect(set).toEqual([]);
  });
});
