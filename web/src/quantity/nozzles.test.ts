import { describe, expect, it } from "vitest";
import type { ValueView } from "@/api/types";
import { draftOf, hasSeparator, isStale, newNozzle, nozzlesText } from "./nozzles";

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

  it("欄の中の区切りで行や欄を増やせない（確定できず、理由を出す）", () => {
    for (const bad of [
      { exhaust: "0 0 -1; b: exhaust 0 1 0" },
      { exhaust: "0 0 -1, position 0 0 5 mm" },
      { exhaust: "0 0 -1\u0085position\u00850 0 5 mm" },
      { position: "0 0 5 mm half_angle 20 deg" },
      { half_angle: "20 deg;" },
      { name: "a: exhaust 0 1 0; b" },
    ]) {
      const rows = [{ ...row, ...bad }];
      expect(hasSeparator(rows)).toBe(true);
      expect(nozzlesText(rows)).toBeNull();
    }
    expect(hasSeparator([{ ...row, exhaust: "0, 0, -1", name: "position" }])).toBe(false);
  });

  it("表は書かれた値から始まり、行を直しても元の値は変わらず、値のほうが変わると古い表になる", () => {
    const value = (exhaust: string): ValueView => ({
      attr: "nozzles",
      value: {
        type: "nozzles",
        nozzles: [{ name: "a", exhaust, position: null, half_angle: null }],
      },
      display: null,
      origin: "override",
      evidence: "unsourced",
      source: null,
      note: null,
      file: null,
      line: null,
    });
    const draft = draftOf(value("0 0 -1"));
    expect(draft.rows).toEqual([row]);
    const edited = { ...draft, rows: [{ ...row, exhaust: "0 0" }] };
    expect(isStale(edited, value("0 0 -1"))).toBe(false);
    expect(isStale(edited, value("0 1 0"))).toBe(true);
    expect(isStale(edited, undefined)).toBe(true);
    expect(draftOf(undefined).rows).toEqual([]);
    expect(isStale(draftOf(undefined), undefined)).toBe(false);
  });

  it("足す行は、使っていない名前と、重ならない key を持つ", () => {
    expect(newNozzle([])).toMatchObject({ key: 0, name: "a" });
    expect(newNozzle([row, { ...row, key: 4, name: "c" }])).toMatchObject({ key: 5, name: "b" });
  });
});
