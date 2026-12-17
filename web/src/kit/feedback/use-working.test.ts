import { describe, expect, it, vi } from "vitest";

// 待機中（状態がまだ false）に ms が 0 になった描画を、フックを差し替えて再現する
vi.mock("react", async (original) => ({
  ...(await original<typeof import("react")>()),
  useState: () => [false, () => {}],
  useEffect: () => {},
}));

import { useAfter } from "./use-working";

describe("useAfter", () => {
  it("待機中に ms が 0 以下になったら、タイマーを待たずに完了とする", () => {
    expect(useAfter(0)).toBe(true);
  });

  it("ms が正のあいだは、状態（タイマーの完了）に従う", () => {
    expect(useAfter(300)).toBe(false);
  });
});
