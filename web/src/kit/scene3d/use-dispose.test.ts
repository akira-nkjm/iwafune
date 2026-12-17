import { describe, expect, it, vi } from "vitest";

// effect を記録して、依存と後始末を手で動かす（DOM の無い vitest の node 環境用）
const effects = vi.hoisted(() => [] as { run: () => unknown; deps: unknown[] }[]);
vi.mock("react", async (original) => ({
  ...(await original<typeof import("react")>()),
  useEffect: (run: () => unknown, deps: unknown[]) => void effects.push({ run, deps }),
}));

import { useDispose } from "./use-dispose";

describe("useDispose", () => {
  it("依存はその 1 つだけで、後始末はその 1 つだけを dispose する", () => {
    const a = { dispose: vi.fn() };
    const b = { dispose: vi.fn() };
    useDispose(a);
    useDispose(b);
    expect(effects[0]?.deps).toEqual([a]);
    const cleanup = effects[0]?.run();
    if (typeof cleanup !== "function") throw new Error("後始末がありません");
    cleanup();
    expect(a.dispose).toHaveBeenCalledTimes(1);
    expect(b.dispose).not.toHaveBeenCalled();
  });
});
