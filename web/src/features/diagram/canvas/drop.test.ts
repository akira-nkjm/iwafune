import { describe, expect, it } from "vitest";
import type { ViewNodePos } from "@/api/types";
import {
  cardNodeId,
  type DiagramCard,
  type DiagramContainer,
  type DiagramModel,
  groupNodeId,
} from "../model";
import { dropped, type Grabbed, type Placed } from "./drop";

const card = cardNodeId("ASSY");
const model = (folded: boolean): DiagramModel => ({
  containers: [],
  cards: [
    { id: card, parent: null, ...(folded ? { folded: { group: "ASSY", parts: 2 } } : {}) },
  ] as unknown as DiagramCard[],
  junctions: [],
  edges: [],
  legend: [],
});
const at = (w: number | null) =>
  new Map<string, ViewNodePos>([["ASSY", { id: "ASSY", x: 0, y: 0, w, h: w }]]);
const parts: Placed["parts"] = [];
const grab = (from: Placed): Grabbed => ({
  ...from,
  sizes: new Map([[card, { width: 150, height: 50 }]]),
});
const moved = [{ id: card, position: { x: 101, y: 48 } }];

describe("動かしたノードを離したときに保存するもの", () => {
  const folded = model(true);
  // 大きさ 700 を保存できたが、設計（大きさ 500）を読み直せていない図
  const unread: Placed = { model: folded, parts, stored: at(500), saved: at(700), revision: "r1" };

  it("動かしている間に大きさを読み直したら、いまの revision と、その設計の大きさを組にする", () => {
    const read: Placed = { ...unread, stored: at(700), revision: "r2" };
    expect(dropped(grab(unread), read, moved)).toEqual({
      rows: [{ id: "ASSY", x: 100, y: 50, w: 700, h: 700 }],
      revision: "r2",
    });
  });

  it("読み直せていなければ、読んだ設計の大きさと revision を送る", () => {
    expect(dropped(grab(unread), unread, moved)).toEqual({
      rows: [{ id: "ASSY", x: 100, y: 50, w: 500, h: 500 }],
      revision: "r1",
    });
  });

  it("動かしたノードの位置か大きさが変わっていたら、始めたときの revision と大きさを送って弾かせる", () => {
    const other: Placed = { ...unread, stored: at(300), saved: at(300), revision: "r2" };
    expect(dropped(grab(unread), other, moved)).toMatchObject({
      rows: [{ w: 500, h: 500 }],
      revision: "r1",
    });
  });

  it("動かしている間に親の枠が動いたら、始めたときの revision を送って弾かせる", () => {
    const frame = groupNodeId("STR");
    const nested = {
      ...folded,
      containers: [{ id: frame, parent: null }] as unknown as DiagramContainer[],
      cards: folded.cards.map((c) => ({ ...c, parent: frame })),
    };
    const from: Placed = { model: nested, parts, stored: at(500), saved: at(500), revision: "r1" };
    const frameAt = new Map([...at(500), ["STR", { id: "STR", x: 300, y: 0, w: null, h: null }]]);
    const to: Placed = { ...from, stored: frameAt, saved: frameAt, revision: "r2" };
    expect(dropped(grab(from), to, moved)?.revision).toBe("r1");
    expect(dropped(grab(from), { ...from, revision: "r2" }, moved)?.revision).toBe("r2");
  });

  it("設計は同じまま図だけが変わったら、送らない", () => {
    expect(dropped(grab(unread), { ...unread, model: model(false) }, moved)).toBeNull();
  });

  it("開いている枠は、始めたときに描いていた大きさを送る", () => {
    const open: Placed = { model: model(false), parts, saved: at(150), stored: at(150) };
    const now = { ...open, revision: "r2" };
    expect(dropped(grab({ ...open, revision: "r1" }), now, moved)).toEqual({
      rows: [{ id: "ASSY", x: 100, y: 50, w: 150, h: 50 }],
      revision: "r2",
    });
  });
});
