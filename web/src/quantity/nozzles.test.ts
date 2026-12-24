import { describe, expect, it } from "vitest";
import { newNozzle, nozzlesText } from "./nozzles";

const row = { key: 0, name: "a", exhaust: "0 0 -1", position: null, half_angle: null };

describe("ノズルの表", () => {
  it("書かれた欄だけを、fune set と同じ書き方の 1 つの文字列にする", () => {
    expect(
      nozzlesText([
        { ...row, position: " 20 0 -50 mm ", half_angle: "20 deg" },
        { ...row, key: 1, name: "b", exhaust: "0 0.6 -0.8", position: "" },
      ]),
    ).toBe("a: exhaust 0 0 -1, position 20 0 -50 mm, half_angle 20 deg; b: exhaust 0 0.6 -0.8");
  });

  it("行が無い・名前か向きが空なら、まだ確定できない", () => {
    expect(nozzlesText([])).toBeNull();
    expect(nozzlesText([{ ...row, name: " " }])).toBeNull();
    expect(nozzlesText([row, { ...row, key: 1, name: "b", exhaust: "" }])).toBeNull();
  });

  it("足す行は、使っていない名前と、重ならない key を持つ", () => {
    expect(newNozzle([])).toMatchObject({ key: 0, name: "a" });
    expect(newNozzle([row, { ...row, key: 4, name: "c" }])).toMatchObject({ key: 5, name: "b" });
  });
});
