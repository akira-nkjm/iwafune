import { describe, expect, it } from "vitest";
import { fitKey, fittedLayers } from "./fit";

const layers = [
  { id: "far", muted: true },
  { id: "chosen", muted: false },
];

describe("図の縮尺を合わせる相手", () => {
  it("選んだフェーズに合わせるときは、控えめに描く層を収める範囲に入れない", () => {
    expect(fittedLayers(layers, "current").map((l) => l.id)).toEqual(["chosen"]);
    expect(fittedLayers(layers, "all").map((l) => l.id)).toEqual(["far", "chosen"]);
  });

  it("選んだフェーズの軌道がこの座標系に無ければ、描く層のすべてに合わせる", () => {
    const only = [{ id: "far", muted: true }];
    expect(fittedLayers(only, "current")).toEqual(only);
  });

  it("印は、選んだフェーズに合わせるときは選び替えで、すべてに合わせるときは描くフェーズで変わる", () => {
    expect(fitKey("current", 0, [0, 1])).toBe(fitKey("current", 0, [0, 1, 2]));
    expect(fitKey("current", 0, [0, 1])).not.toBe(fitKey("current", 1, [0, 1]));
    expect(fitKey("all", 0, [0, 1])).toBe(fitKey("all", 1, [0, 1]));
    expect(fitKey("all", 0, [0, 1])).not.toBe(fitKey("all", 0, [0]));
  });
});
