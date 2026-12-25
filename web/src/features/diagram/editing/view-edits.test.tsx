import { renderToStaticMarkup } from "react-dom/server";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useViewEdits, VIEW } from "./view-edits";

const state = vi.hoisted(() => ({ mutateAsync: vi.fn() }));
vi.mock("@/api/ops", () => ({ useApplyOps: () => ({ mutateAsync: state.mutateAsync }) }));

const probe: { hook?: ReturnType<typeof useViewEdits> } = {};
function Probe() {
  probe.hook = useViewEdits();
  return null;
}

/** 位置の保存を 1 回送り、終わるまで待って、`onUnchanged` が呼ばれた回数を返す */
async function unchangedAfter(answer: Promise<unknown>) {
  state.mutateAsync.mockReturnValue(answer);
  renderToStaticMarkup(<Probe />);
  const onUnchanged = vi.fn();
  const ops = [{ op: "set_view_layout" as const, view: VIEW, nodes: [], remove: [] }];
  probe.hook?.send({ ops, summary: "x", revision: "r1", onUnchanged });
  expect(state.mutateAsync).toHaveBeenCalledWith({ ops, summary: "x", revision: "r1" });
  await new Promise((resolve) => setTimeout(resolve, 0));
  return onUnchanged.mock.calls.length;
}

describe("配置の編集の終わり", () => {
  beforeEach(() => state.mutateAsync.mockReset());

  it("設計が変わったら呼ばない（送った位置は、新しい設計が届くまで描く）", async () => {
    const changed = [{ path: "view/electrical.toml" }];
    expect(await unchangedAfter(Promise.resolve({ changed }))).toBe(0);
  });

  it("弾かれたときも、いまの設計と同じで何も書かれなかったときも、送った位置を外させる", async () => {
    expect(await unchangedAfter(Promise.reject(new Error("409")))).toBe(1);
    expect(await unchangedAfter(Promise.resolve({ changed: [] }))).toBe(1);
  });
});
