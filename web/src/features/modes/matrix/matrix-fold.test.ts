import { describe, expect, it } from "vitest";
import { modesJa } from "@/i18n/modes/ja";
import { fixture } from "@/test/fixture";
import type { ModeDraft } from "../draft/draft";
import { foldGroups } from "./matrix-fold";
import { matrixGroups } from "./matrix-rows";

const groups = (draft: ModeDraft = new Map()) => matrixGroups(fixture, draft, null, modesJa.modes);

describe("foldGroups", () => {
  it("何もたたまなければ、行もセルの位置もそのまま", () => {
    const shown = foldGroups(groups(), new Set());
    expect(shown.map((g) => g.rows)).toEqual(groups().map((g) => g.rows));
    expect(shown.every((g) => g.folded === null)).toBe(true);
  });

  it("たたんだサブシステムの行を外し、残りの行の番号を詰める（矢印キーがたたんだ部品を飛ばす）", () => {
    const shown = foldGroups(groups(), new Set(["comm"]));
    expect(shown.map((g) => [g.group, g.count, g.rows.map((r) => r.part)])).toEqual([
      ["aocs", 1, ["RW_X"]],
      ["comm", 1, []],
      ["power", 1, ["PCDU"]],
    ]);
    expect(shown.flatMap((g) => g.rows.map((r) => r.cells[0]?.at.row))).toEqual([0, 1]);
  });

  it("モードごとにオン（間欠を含む）の部品を数え、未指定は数えない", () => {
    const comm = foldGroups(groups(), new Set(["comm"]))[1];
    expect(comm?.folded).toEqual([
      { mode: "NOMINAL", on: 1, changed: false },
      { mode: "SAFE", on: 0, changed: false },
    ]);
  });

  it("たたんだ中の下書きは数に入れ、変更のあるモードに印を付ける", () => {
    const draft: ModeDraft = new Map([["SAFE", new Map([["TRX", { state: "tx", duty: {} }]])]]);
    expect(foldGroups(groups(draft), new Set(["comm"]))[1]?.folded).toEqual([
      { mode: "NOMINAL", on: 1, changed: false },
      { mode: "SAFE", on: 1, changed: true },
    ]);
  });
});
