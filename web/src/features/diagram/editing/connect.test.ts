import { describe, expect, it } from "vitest";
import type { DesignView } from "@/api/types";
import { type DiagramModel, portId } from "../model";
import { connectIntent, portNetsOf, takenPort } from "./connect";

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
  it("分岐点とは、未接続のポートだけがつながる（ネットにあるポートを付け替えない）", () => {
    const at = { ...model, junctions: [{ id: "junction:SA", net: "SA" }] } as DiagramModel;
    const nets = portNetsOf(design);
    const from = { source: "junction:SA", sourceHandle: null };
    const to = (part: string, port: string) => ({ target: part, targetHandle: `${part}.${port}` });
    expect(connectIntent(at, { ...from, ...to("TRX", "RF") }, nets)).toEqual({
      kind: "join",
      part: "TRX",
      port: "RF",
      net: "SA",
    });
    expect(connectIntent(at, { ...from, ...to("PCDU", "CAN1") }, nets).kind).toBe("invalid");
    const back = {
      source: "PCDU",
      sourceHandle: "PCDU.CAN1",
      target: "junction:SA",
      targetHandle: null,
    };
    expect(connectIntent(at, back, nets).kind).toBe("invalid");
  });
  it("両方とも未接続なら新しいネット", () => {
    const intent = connectIntent(model, drag("TRX", "RF", "OBC", "CAN1"), portNetsOf(design));
    expect(intent.kind).toBe("new_net");
  });
});

describe("新しいネットを作る間の端子", () => {
  const nets = new Map([
    ["OBC.can", null],
    ["RW_X.can", "BUS_NEW"],
    ["RW_Y.can", "BUS_CAN"],
  ]);

  it("どちらも未接続か、いま作ったネットに入っているなら、確定してよい", () => {
    expect(takenPort(nets, ["OBC.can", "RW_X.can"], "BUS_NEW")).toBeNull();
  });

  it("開いている間にほかのネットに入った端子を返す", () => {
    const taken = takenPort(nets, ["OBC.can", "RW_Y.can"], "BUS_NEW");
    expect(taken).toEqual({ port: "RW_Y.can", net: "BUS_CAN" });
  });
});
