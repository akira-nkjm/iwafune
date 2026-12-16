import { describe, expect, it } from "vitest";
import { findElement } from "@/test/elements";
import { fixture } from "@/test/fixture";
import { DiagramInspector } from "./DiagramInspector";
import { buildModel } from "./model";
import { NetInspector } from "./NetInspector";

describe("ダイアグラムのインスペクタ", () => {
  it("ネットごとに編集の状態を分ける（鍵がネットの ID）", () => {
    const model = buildModel(fixture, {
      layers: new Set(["power", "signal"]),
      mergeSiblings: false,
    });
    const net = fixture.nets[0];
    if (!net) throw new Error("fixture");
    const tree = DiagramInspector({
      design: fixture,
      model,
      selected: { kind: "net", id: net.id },
      onSelect: () => {},
    });
    const el = findElement(tree, (props) => "net" in props);
    expect(el?.type).toBe(NetInspector);
    expect(el?.key).toBe(net.id);
  });
});
