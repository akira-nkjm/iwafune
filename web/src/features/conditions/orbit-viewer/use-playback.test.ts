import { describe, expect, it } from "vitest";
import { advance, PLAY_SECONDS } from "./use-playback";

describe("再生の進め方", () => {
  const span = 4000;

  it("速さ 1 倍では 1 周を PLAY_SECONDS 秒で進む", () => {
    const r = advance(0, 0.05, { span, speed: 1, repeats: true });
    expect(r.t).toBeCloseTo((0.05 * span) / PLAY_SECONDS, 9);
    expect(r.ended).toBe(false);
    // 速さは比例する
    expect(advance(0, 0.05, { span, speed: 4, repeats: true }).t).toBeCloseTo(
      (4 * 0.05 * span) / PLAY_SECONDS,
      9,
    );
  });

  it("周期的な軌道は終わりで先頭に戻り、1 回限りの軌道は端で止まる", () => {
    const near = span - 10;
    const wrap = advance(near, 0.1, { span, speed: 8, repeats: true });
    expect(wrap.ended).toBe(false);
    expect(wrap.t).toBeLessThan(span / 2);
    expect(advance(near, 0.1, { span, speed: 8, repeats: false })).toEqual({
      t: span,
      ended: true,
    });
  });

  it("1 フレームの実時間は上限で切る（タブを離れて戻ったときに飛ばない）", () => {
    const long = advance(0, 30, { span, speed: 1, repeats: true });
    const capped = advance(0, 0.1, { span, speed: 1, repeats: true });
    expect(long.t).toBe(capped.t);
  });

  it("時刻の幅が 0 なら進まない", () => {
    expect(advance(5, 0.1, { span: 0, speed: 1, repeats: true })).toEqual({ t: 0, ended: true });
  });
});
