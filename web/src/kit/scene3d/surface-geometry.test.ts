import { BufferAttribute } from "three";
import { describe, expect, it, vi } from "vitest";
import type { SurfaceMesh } from "@/api/types";
import { createSurface, recolorSurface } from "./surface-geometry";

/** 1 枚の四角形（4 節点） */
const MESH = {
  nodes: [
    [0, 0, 0],
    [1, 0, 0],
    [1, 1, 0],
    [0, 1, 0],
  ],
  groups: [{ quads: [[0, 1, 2, 3]] }],
} as unknown as SurfaceMesh;

const colorOf = (g: ReturnType<typeof createSurface>) => g.getAttribute("color") as BufferAttribute;
const position = () => new BufferAttribute(new Float32Array(12), 3);

describe("recolorSurface", () => {
  it("値が変わっても同じジオメトリのまま色だけ替え、共有している位置の属性を捨てない", () => {
    const pos = position();
    const g = createSurface(pos, [0, 0, 1, 1], false, MESH);
    const dispose = vi.fn();
    g.addEventListener("dispose", dispose);
    const before = Array.from(colorOf(g).array);
    const version = colorOf(g).version;
    expect(recolorSurface(g, [1, 1, 0, 0], false)).toBe(true);
    expect(Array.from(colorOf(g).array)).not.toEqual(before);
    expect(colorOf(g).version).toBeGreaterThan(version);
    expect(g.getAttribute("position")).toBe(pos);
    expect(dispose).not.toHaveBeenCalled();
  });

  it("値の数が変わったら色だけでは足りないと知らせる", () => {
    const g = createSurface(position(), [0, 0, 1, 1], false, MESH);
    expect(recolorSurface(g, [0, 1], false)).toBe(false);
  });
});
