import { describe, expect, it } from "vitest";
import { earthFrame, orbitViewFixture, rotatingFixture, sunEarthFrame } from "@/test/orbit-view";
import {
  companionsNow,
  companionsOf,
  edgeArrow,
  niceTicks,
  partnerAt,
  partnerAtPhase,
  partnerOf,
  planeBounds,
  rotatingFramesOf,
  rotatingPath,
  toPlane,
  xPointsAway,
} from "./rotating-model";

describe("回転座標系の見方の選び", () => {
  it("原点が中心天体で、フレームの区間を含む座標系だけを選ぶ", () => {
    expect(rotatingFramesOf(rotatingFixture, earthFrame)).toEqual([0]);
    // API が座標系を出さなければ、見方は出ない
    expect(rotatingFramesOf(orbitViewFixture, earthFrame)).toEqual([]);
    // 区間が違えば出ない
    expect(rotatingFramesOf(rotatingFixture, { ...earthFrame, phases: [1, 2] })).toEqual([]);
    // 原点が違うフレームには出ない
    expect(rotatingFramesOf(rotatingFixture, { ...earthFrame, central: "moon" })).toEqual([]);
  });

  it("区間の位置の列は API の回転座標系の位置（時刻は元の区間のまま、同じ添字）", () => {
    const path = rotatingPath(rotatingFixture, sunEarthFrame, 0);
    expect(path?.t_s).toEqual(rotatingFixture.phases[0]?.path?.t_s);
    expect(path?.position_m[0]).toEqual([-0, 7_000_000, 0]);
    expect(path?.position_m[1]).toEqual([-7_000_000, 0, 0]);
    // 座標系に無い区間・位置の列の長さが時刻と合わない区間は無い
    expect(rotatingPath(rotatingFixture, sunEarthFrame, 1)).toBeNull();
    const broken = {
      ...sunEarthFrame,
      phases: [
        {
          phase: 0,
          position_m: [[1, 2, 3]] as [number, number, number][],
          one_period_only: false,
          companions: [],
        },
      ],
    };
    expect(rotatingPath(rotatingFixture, broken, 0)).toBeNull();
  });
});

describe("組のもう一方の天体・輪・+x の向き", () => {
  it("役割で引く: 組のもう一方（太陽）・原点のまわりを回る天体（月）", () => {
    expect(partnerOf(sunEarthFrame)?.body).toBe("sun");
    expect(companionsOf(sunEarthFrame).map((b) => b.body)).toEqual(["moon"]);
  });

  it("太陽は −x の遠く。時刻はミッションの時計（区間の始めからの秒に区間の始めを足す）", () => {
    expect(partnerAt(sunEarthFrame, 5000)).toEqual([-1.5e11, 0, 0]);
    expect(partnerAtPhase(rotatingFixture, sunEarthFrame, 0, 5000)).toEqual([-1.5e11, 0, 0]);
  });

  it("月の時刻の位置は、区間ごとの位置の列から（時刻は区間の始めからの秒で、輪の時刻とは別）", () => {
    expect(companionsNow(sunEarthFrame, 0, 0).map((c) => [c.body.body, c.at])).toEqual([
      ["moon", [0, -3.8e8, 0]],
    ]);
    expect(companionsNow(sunEarthFrame, 0, 2000)[0]?.at).toEqual([1.9e8, -1.9e8, 0]);
    // 座標系に無い区間には無い
    expect(companionsNow(sunEarthFrame, 1, 0)).toEqual([]);
  });

  it("原点が副天体なら +x は主天体から遠ざかり、原点が主天体なら +x は副天体へ向かう", () => {
    expect(xPointsAway(sunEarthFrame)).toBe(true);
    expect(xPointsAway({ ...sunEarthFrame, primary: "earth", secondary: "moon" })).toBe(false);
  });
});

describe("平面への射影と図の窓", () => {
  it("射影は z を捨てるだけ", () => {
    expect(
      toPlane([
        [1, 2, 3],
        [-4, 5, 6],
      ]),
    ).toEqual([
      [1, 2],
      [-4, 5],
    ]);
  });

  it("範囲は点と原点を収める長方形（x と y の半幅は別）", () => {
    const w = planeBounds(
      [
        [10, 0],
        [30, 5],
      ],
      0,
    );
    expect(w.cx).toBe(15);
    expect(w.cy).toBe(2.5);
    // 広がりは x が 30（原点を含む）、y が 5: 半幅は 30 / 2 × 1.12 と 5 / 2 × 1.12
    expect(w.hx).toBeCloseTo(16.8, 9);
    expect(w.hy).toBeCloseTo(2.8, 9);
    // 点が無ければ、原点の天体
    const empty = planeBounds([], 100);
    expect([empty.cx, empty.cy]).toEqual([0, 0]);
    expect(empty.hx).toBeCloseTo(112, 9);
    expect(empty.hy).toBeCloseTo(112, 9);
  });

  it("軌跡が片側に偏っていても、原点の天体の全体を収める", () => {
    const radius = 6_400_000;
    const w = planeBounds(
      [
        [-2 * radius, 0],
        [0, 2 * radius],
        [2 * radius, 0],
      ],
      radius,
    );
    expect(w.cy - w.hy).toBeLessThan(-radius);
    expect(w.cy + w.hy).toBeGreaterThan(2 * radius);
    expect(w.cx - w.hx).toBeLessThan(-2 * radius);
    expect(w.cx + w.hx).toBeGreaterThan(2 * radius);
  });

  it("目盛りは 1・2・5 の倍数で、窓の中だけ", () => {
    expect(niceTicks(-8, 8)).toEqual([-5, 0, 5]);
    const ticks = niceTicks(-1.3e9, 0.7e9);
    expect(ticks.every((v) => v >= -1.3e9 && v <= 0.7e9)).toBe(true);
    expect(ticks).toContain(0);
    expect(niceTicks(1, 1)).toEqual([]);
  });

  it("窓の外の天体は、原点からその向きへ縁の手前まで矢印を描く。窓の中なら記号（矢印なし）", () => {
    const w = { cx: 0, cy: 0, hx: 100, hy: 100 };
    // −x の遠く: 矢印は −x へ、縁（−100）の 0.9 倍のところまで
    const a = edgeArrow([0, 0], [-1.5e11, 0], w);
    expect(a?.[0]).toBeCloseTo(-90, 9);
    expect(a?.[1]).toBeCloseTo(0, 9);
    // 斜めの向きは、近いほうの境で止まる
    const b = edgeArrow([0, 0], [1e9, 5e8], w);
    expect(b?.[0]).toBeCloseTo(90, 9);
    expect(b?.[1]).toBeCloseTo(45, 9);
    expect(edgeArrow([0, 0], [50, 10], w)).toBeNull();
    // 窓を動かして原点が外に出たら、矢印は描かない
    expect(edgeArrow([0, 0], [-1.5e11, 0], { cx: 300, cy: 0, hx: 100, hy: 100 })).toBeNull();
  });
});
