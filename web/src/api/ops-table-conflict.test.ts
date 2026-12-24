import { MutationObserver, QueryClient } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { keys } from "./keys";
import { type AttrOwner, setTextOptions } from "./ops-apply";
import type { ValueView } from "./types";

const sent = { ops: 0 };

vi.mock("./client", async (original) => ({
  ...(await original<typeof import("./client")>()),
  api: vi.fn(async (path: string) => {
    if (path === "/ops") sent.ops += 1;
    return { cli: [], changed: [], diagnostics: [] };
  }),
}));

const view = (value: ValueView["value"]): ValueView => ({
  attr: "x",
  value,
  display: null,
  origin: "override",
  evidence: "unsourced",
  source: null,
  note: null,
  file: null,
  line: null,
});
const nozzles = (exhaust: string) =>
  view({
    type: "nozzles",
    nozzles: [{ name: "a", exhaust, position: null, half_angle: null }],
  });

/** 欄は `shown`、版を取る設計は `now` を持つときに送る（部品の詳細より設計が先に新しくなった状態） */
async function send(shown: ValueView | undefined, now: ValueView | undefined): Promise<boolean> {
  const values = (v: ValueView | undefined): Record<string, ValueView> => (v ? { x: v } : {});
  const qc = new QueryClient();
  qc.setQueryData(keys.design, {
    project: { revision: "r2" },
    defs: { budget_kinds: [] },
    parts: [{ id: "T", paths: {}, values: values(now) }],
  });
  const owner: AttrOwner = { kind: "part", owner: { id: "T", paths: {}, values: values(shown) } };
  const edit = { path: "T.x", value: "v", summary: "s", shown: { owner, attr: "x" } };
  return new MutationObserver(qc, setTextOptions(qc)).mutate(edit).then(
    () => true,
    () => false,
  );
}

describe("表全体を置き換える値の競合", () => {
  beforeEach(() => {
    sent.ops = 0;
  });

  it("欄の表が、版を取った設計の表より古ければ、送らずに弾く", async () => {
    expect(await send(nozzles("0 0 -1"), nozzles("0 1 0"))).toBe(false);
    expect(await send(undefined, nozzles("0 1 0"))).toBe(false);
    expect(await send(nozzles("0 0 -1"), undefined)).toBe(false);
    // 行は同じで、座標系だけが書かれた（文字列で直せなくなり、`input_text` が返らない）
    const editable = { ...nozzles("0 0 -1"), input_text: "a: exhaust 0 0 -1" };
    expect(await send(editable, nozzles("0 0 -1"))).toBe(false);
    expect(sent.ops).toBe(0);
  });

  it("文字列で残せない座標系がベクトルに書かれていれば、送らずに弾く", async () => {
    const vector = (z: number, frame: string | null) => ({
      ...view({ type: "vector", x: 0, y: 0, z, unit: "", si: [0, 0, z], frame }),
      ...(frame ? {} : { input_text: `0 0 ${z}` }),
    });
    expect(await send(vector(1, null), vector(1, "body"))).toBe(false);
    expect(await send(undefined, vector(1, "body"))).toBe(false);
    // 単位が読めないと、書かれていても値の型は `unset` で、`input_text` も無い
    expect(await send(vector(1, null), view({ type: "unset" }))).toBe(false);
    expect(sent.ops).toBe(0);
    // 座標系の無いベクトルは、打った値で置き換える
    expect(await send(vector(1, null), vector(2, null))).toBe(true);
    // 消されただけの値（どこにも書かれていない）には、打った値を書ける
    const cleared: ValueView = { ...view({ type: "unset" }), origin: "unset" };
    expect(await send(vector(1, null), cleared)).toBe(true);
  });

  it("同じ表と、表でない値は送る", async () => {
    expect(await send(nozzles("0 0 -1"), nozzles("0 0 -1"))).toBe(true);
    expect(await send(undefined, undefined)).toBe(true);
    const text = (value: string) => view({ type: "text", value });
    expect(await send(text("a"), text("b"))).toBe(true);
    expect(sent.ops).toBe(3);
  });
});
