import { describe, expect, it } from "vitest";
import { readFolded, writeFolded } from "./fold-state";

function memory() {
  const m = new Map<string, string>();
  return {
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, v),
    removeItem: (k: string) => void m.delete(k),
  };
}

describe("diagram fold state", () => {
  it("is empty when nothing is saved", () => {
    expect(readFolded("/p", memory()).size).toBe(0);
  });
  it("round-trips per project and drops unknown ids", () => {
    const s = memory();
    writeFolded("/a", new Set(["x", "gone"]), (id) => id !== "gone", s);
    expect([...readFolded("/a", s)]).toEqual(["x"]);
    expect(readFolded("/b", s).size).toBe(0);
  });
  it("ignores corrupt data", () => {
    const s = memory();
    s.setItem("iwafune.diagram.folded./a", "{oops");
    expect(readFolded("/a", s).size).toBe(0);
  });
});
