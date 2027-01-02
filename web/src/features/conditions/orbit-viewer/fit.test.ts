import { describe, expect, it } from "vitest";
import { fitKey, fittedLayers } from "./fit";

const layers = [
  { id: "far", muted: true },
  { id: "chosen", muted: false },
];

const phases = [
  { id: "leo", central: "earth" },
  { id: "transfer", central: "sun" },
  { id: "lunar", central: "moon" },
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
    expect(fitKey("current", 0, [0, 1], phases)).toBe(fitKey("current", 0, [0, 1, 2], phases));
    expect(fitKey("current", 0, [0, 1], phases)).not.toBe(fitKey("current", 1, [0, 1], phases));
    expect(fitKey("all", 0, [0, 1], phases)).toBe(fitKey("all", 1, [0, 1], phases));
    expect(fitKey("all", 0, [0, 1], phases)).not.toBe(fitKey("all", 0, [0], phases));
  });

  it("再取得で同じ添字のフェーズや中心天体が替わると印が変わり、並びだけが変わったときは変わらない", () => {
    const before = fitKey("current", 0, [0], phases);
    const moved = [{ id: "leo", central: "moon" }, ...phases.slice(1)];
    expect(fitKey("current", 0, [0], moved)).not.toBe(before);
    expect(fitKey("all", 0, [0], moved)).not.toBe(fitKey("all", 0, [0], phases));
    expect(fitKey("current", 0, [0], phases.slice(1))).not.toBe(before);
    expect(fitKey("current", 1, [1], [phases[2], phases[0]] as typeof phases)).toBe(before);
  });

  it("すべてに合わせるときも、フェーズの並びだけが変わったら印は変わらない", () => {
    const [a, b] = phases;
    expect(fitKey("all", 0, [0, 1], [b, a] as typeof phases)).toBe(
      fitKey("all", 0, [0, 1], phases),
    );
  });

  it("ID の無いフェーズどうしも、選び替えで印が変わる", () => {
    const unnamed = [
      { id: null, central: "earth" },
      { id: null, central: "earth" },
    ];
    expect(fitKey("current", 0, [0, 1], unnamed)).not.toBe(fitKey("current", 1, [0, 1], unnamed));
  });
});
