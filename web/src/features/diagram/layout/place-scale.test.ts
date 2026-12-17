import { describe, expect, it, vi } from "vitest";
import type { DiagramModel } from "../model";

// 見積もり（estimate）を呼んだ回数を数える。1 回は配置全体の組み直しなので、回数が配置にかかる時間の目安になる
const calls = vi.hoisted(() => ({ n: 0 }));
vi.mock("./estimate", async (original) => {
  const real = await original<typeof import("./estimate")>();
  return {
    ...real,
    estimate: (...args: Parameters<typeof real.estimate>) => {
      calls.n++;
      return real.estimate(...args);
    },
  };
});

import { planLayout } from "./layout";

/** サブシステムの枠を使わず、部品を平置きして環状につないだ図（いちばん外のものが n 個になる） */
function flatRing(n: number): DiagramModel {
  const cards = Array.from({ length: n }, (_, i) => ({
    id: `card:P${i}`,
    label: `P${i}`,
    sub: "x",
    role: null,
    tone: "blue",
    members: [`P${i}`],
    count: 1,
    parent: null,
    ports: [
      { id: `card:P${i}::A`, port: "A" },
      { id: `card:P${i}::B`, port: "B" },
    ],
    assembly: false,
  }));
  const edges = Array.from({ length: n }, (_, i) => ({
    id: `N${i}#0`,
    layer: "signal",
    nets: [`N${i}`],
    ends: "",
    source: { node: `card:P${i}`, port: `card:P${i}::A` },
    target: { node: `card:P${(i + 1) % n}`, port: `card:P${(i + 1) % n}::B` },
    label: null,
    sourceLabel: "A",
    targetLabel: "B",
    color: "x",
    dashed: false,
    detach: null,
  }));
  return { containers: [], cards, junctions: [], edges, legend: [] } as unknown as DiagramModel;
}

describe("大きい図の配置の探索", () => {
  it("平置きで外側のものが多くても、見積もりの回数は根の数の 2 乗に比べて十分少ない", () => {
    const roots = 80;
    calls.n = 0;
    planLayout(flatRing(roots));
    // 打ち切る前は 5 万回あまり（根が 80 で 18 秒）。打ち切ったあとは数千回
    expect(calls.n).toBeLessThan(12_000);
  }, 120_000);
});
