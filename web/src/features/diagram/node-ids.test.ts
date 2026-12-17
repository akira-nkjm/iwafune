import { describe, expect, it } from "vitest";
import { diagramDemo as model } from "@/test/diagram-model";
import { cardNodeId, groupNodeId, junctionNodeId, viewIdOf } from "./model";

describe("ノード ID と保存の ID", () => {
  it("ノード ID を作る関数と引き戻す関数が対になる", () => {
    expect(viewIdOf(cardNodeId("RW_X"))).toBe("RW_X");
    expect(viewIdOf(groupNodeId("power"))).toBe("power");
    expect(viewIdOf(junctionNodeId("P5V"))).toBe("P5V");
    // 接頭辞のように見える部分が ID の中にあっても、先頭の 1 つだけを外す
    expect(viewIdOf(cardNodeId("group:x"))).toBe("group:x");
    expect(viewIdOf("RW_X")).toBe("RW_X");
  });

  it("デモの枠とカードのノード ID は、保存の ID（グループ・部品の ID）に戻る", () => {
    for (const c of model.containers) expect(groupNodeId(viewIdOf(c.id))).toBe(c.id);
    for (const c of model.cards) expect(cardNodeId(viewIdOf(c.id))).toBe(c.id);
  });
});
