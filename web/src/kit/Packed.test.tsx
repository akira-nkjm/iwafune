import { Children } from "react";
import { describe, expect, it } from "vitest";
import { packedSignature } from "./Packed";

const sig = (keys: string[]) =>
  packedSignature(Children.toArray(keys.map((k) => <div key={k}>{k}</div>)));

describe("packedSignature", () => {
  it("個数が同じでも、別の子に入れ替わったら変わる（監視し直す合図）", () => {
    expect(sig(["a", "b"])).not.toBe(sig(["a", "c"]));
  });

  it("同じ子の並びなら変わらない", () => {
    expect(sig(["a", "b"])).toBe(sig(["a", "b"]));
  });

  it("key の無い子（文字）は位置で区別する", () => {
    expect(packedSignature(["x", "y"])).toBe(packedSignature(["z", "w"]));
    expect(packedSignature(["x"])).not.toBe(packedSignature(["x", "y"]));
  });
});
