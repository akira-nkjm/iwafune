import { describe, expect, it } from "vitest";
import type { DesignView } from "@/api/types";
import { type DiagramModel, portId } from "../model";
import { connectIntent, portNetsOf } from "./connect";

const card = (part: string, ports: string[]) => ({
  id: part,
  members: [part],
  ports: ports.map((port) => ({ id: `${part}.${port}`, port })),
});
const model = {
  containers: [],
  cards: [card("TRX", ["RF"]), card("PCDU", ["CAN1"]), card("OBC", ["CAN1"])],
  junctions: [],
  edges: [],
  legend: [],
} as unknown as DiagramModel;
const design = {
  parts: [
    { id: "TRX", ports: [{ id: "RF", net: null }] },
    { id: "PCDU", ports: [{ id: "CAN1", net: "CAN" }] },
    { id: "OBC", ports: [{ id: "CAN1", net: null }] },
  ],
} as unknown as DesignView;

const drag = (source: string, sh: string, target: string, th: string) => ({
  source,
  sourceHandle: `${source}.${sh}`,
  target,
  targetHandle: `${target}.${th}`,
});

describe("connectIntent（ドラッグで繋ぐ）", () => {
  it("未接続のポートを、ネットにあるポートへ繋ぐと、そのネットへ参加する", () => {
    const intent = connectIntent(model, drag("TRX", "RF", "PCDU", "CAN1"), portNetsOf(design));
    expect(intent).toEqual({ kind: "join", part: "TRX", port: "RF", net: "CAN" });
  });
  it("点を描かないポート（まとめた線の先頭でないもの）へ落としても、そのポートのネットへ参加する", () => {
    const bundled = {
      ...model,
      cards: [model.cards[0], { id: "card:PCDU", members: ["PCDU"], ports: [], bundled: ["CAN1"] }],
    } as unknown as DiagramModel;
    const c = {
      source: "TRX",
      sourceHandle: "TRX.RF",
      target: "card:PCDU",
      targetHandle: portId("card:PCDU", "CAN1"),
    };
    expect(connectIntent(bundled, c, portNetsOf(design))).toEqual({
      kind: "join",
      part: "TRX",
      port: "RF",
      net: "CAN",
    });
  });
  it("両方とも未接続なら新しいネット", () => {
    const intent = connectIntent(model, drag("TRX", "RF", "OBC", "CAN1"), portNetsOf(design));
    expect(intent.kind).toBe("new_net");
  });
});
