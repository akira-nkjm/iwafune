import { MutationObserver, QueryClient } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { keys } from "./keys";
import { type AttrOwner, setTextOptions } from "./ops-apply";
import type { AttrInput, ValueView } from "./types";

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
const framedNozzles = (exhaust: string) =>
  view({
    type: "nozzles",
    nozzles: [{ name: "a", exhaust, position: null, half_angle: null }],
  });
/** 座標系の無い値には、欄に入れる文字列が付く */
const nozzles = (exhaust: string): ValueView => ({
  ...framedNozzles(exhaust),
  input_text: `a: exhaust ${exhaust}`,
});
const vector = (z: number, frame: string | null): ValueView => ({
  ...view({ type: "vector", x: 0, y: 0, z, unit: "", si: [0, 0, z], frame }),
  ...(frame ? {} : { input_text: `0 0 ${z}` }),
});

type Shown = ValueView | undefined;

/** 欄は `shown`、版を取る設計は `now` を持つときに、`kind` の属性を送る（部品の詳細より設計が先に新しくなった状態） */
async function send(kind: AttrInput["kind"], shown: Shown, now: Shown): Promise<boolean> {
  const values = (v: Shown): Record<string, ValueView> => (v ? { x: v } : {});
  const qc = new QueryClient();
  qc.setQueryData(keys.design, {
    project: { revision: "r2" },
    defs: { budget_kinds: [], attributes: [{ id: "x", input: { kind } }] },
    parts: [{ id: "T", paths: {}, values: values(now) }],
  });
  const owner: AttrOwner = { kind: "part", owner: { id: "T", paths: {}, values: values(shown) } };
  const edit = { path: "T.x", value: "v", summary: "s", shown: { owner, attr: "x" } };
  return new MutationObserver(qc, setTextOptions(qc)).mutate(edit).then(
    () => true,
    () => false,
  );
}

describe("気づかずに消してしまう保存を止める", () => {
  beforeEach(() => {
    sent.ops = 0;
  });

  it("ノズル: 欄の表が、版を取った設計の表と違えば送らない", async () => {
    const [a, b] = [nozzles("0 0 -1"), nozzles("0 1 0")];
    expect(await send("nozzles", a, b)).toBe(false);
    expect(await send("nozzles", undefined, b)).toBe(false);
    expect(await send("nozzles", a, undefined)).toBe(false);
    expect(sent.ops).toBe(0);
    expect(await send("nozzles", a, nozzles("0 0 -1"))).toBe(true);
    expect(await send("nozzles", undefined, undefined)).toBe(true);
  });

  it("座標系の書かれたベクトル・ノズル（`input_text` が無い）には、欄に何が出ていても送らない", async () => {
    const framed = vector(1, "body");
    // 行は同じで、座標系だけが書かれた
    expect(await send("nozzles", nozzles("0 0 -1"), framedNozzles("0 0 -1"))).toBe(false);
    for (const shown of [vector(1, null), undefined, framed])
      expect(await send("vector", shown, framed)).toBe(false);
    // 単位が読めないと、書かれていても値の型は `unset` で届く
    expect(await send("vector", vector(1, null), view({ type: "unset" }))).toBe(false);
    expect(sent.ops).toBe(0);
  });

  it("1 つの値を打ち直す欄は、打った値で置き換える", async () => {
    expect(await send("vector", vector(1, null), vector(2, null))).toBe(true);
    // 消されただけの値（どこにも書かれていない）
    const cleared: ValueView = { ...view({ type: "unset" }), origin: "unset" };
    expect(await send("vector", vector(1, null), cleared)).toBe(true);
    const text = (value: string) => view({ type: "text", value });
    expect(await send("text", text("a"), text("b"))).toBe(true);
    // 単位の読めない量は、打ち直して直せる
    expect(await send("quantity", undefined, view({ type: "unset" }))).toBe(true);
  });
});
