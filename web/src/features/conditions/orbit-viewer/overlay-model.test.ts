import { describe, expect, it } from "vitest";
import { earthPhase, orbitViewFixture } from "@/test/orbit-view";
import { footprintsAt, rotationAt, sampleIndex, visibleStationsAt } from "./overlay-model";
import { trackLayers } from "./viewer-data";

const { stations } = orbitViewFixture;

describe("軌道の表示用データ", () => {
  it("UTC 日付と可視範囲は最も近いサンプル、自転角は連続量として扱う", () => {
    expect(sampleIndex(earthPhase, -10)).toBe(0);
    expect(sampleIndex(earthPhase, 1400)).toBe(1);
    expect(sampleIndex(earthPhase, 1500)).toBe(2);
    expect(sampleIndex(earthPhase, 5000)).toBe(4);
    expect(footprintsAt(earthPhase, stations, 1500)[0]?.radius).toBe(0.3);
    expect(rotationAt(earthPhase, 1500)).toBeCloseTo(6.35);
  });

  it("可視は区間の端を含み、サンプルの時刻には丸めない", () => {
    expect(visibleStationsAt(earthPhase, stations, 1399)).toEqual([]);
    expect(visibleStationsAt(earthPhase, stations, 1400)).toEqual(stations);
    expect(visibleStationsAt(earthPhase, stations, 1800)).toEqual(stations);
    expect(visibleStationsAt(earthPhase, stations, 1801)).toEqual([]);
  });

  it("日付変更線をまたぐ可視区間は地上軌跡の線分ごとに切り出す", () => {
    const [layer] = trackLayers(orbitViewFixture, [0], true, 0);
    expect(layer?.visibility[0]?.segments).toEqual([
      [
        [174, 28],
        [180, 30],
      ],
      [
        [-180, 30],
        [-162, 18],
      ],
    ]);
    expect(trackLayers(orbitViewFixture, [0], false, 0)[0]?.visibility).toEqual([]);
  });
});
