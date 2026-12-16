import { describe, expect, it } from "vitest";
import { type Packing, pack, type Tree } from "./pack";

describe("組立品の寸法", () => {
  it("端子の配置に必要な最小寸法（sizeOf）が、中身から決まる寸法より大きければそれを下回らない", () => {
    const tree: Tree = {
      roots: ["A"],
      children: new Map([["A", ["a1"]]]),
      parent: new Map([
        ["A", null],
        ["a1", "A"],
      ]),
      assemblies: new Set(["A"]),
      frames: new Set(),
    };
    const packing: Packing = { order: new Map(), columns: new Map() };
    const sizeOf = (id: string) =>
      id === "A" ? { width: 400, height: 900 } : { width: 120, height: 52 };
    const box = pack(tree, packing, sizeOf).get("A");
    expect(box?.height).toBeGreaterThanOrEqual(900);
    expect(box?.width).toBeGreaterThanOrEqual(400);
  });
});
