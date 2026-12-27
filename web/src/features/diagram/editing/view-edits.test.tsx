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

/** 位置の保存を 1 回送り、終わるまで待って、`onDone` に渡されたもの（設計が変わったか）を返す */
async function doneAfter(answer: Promise<unknown>) {
  state.mutateAsync.mockReturnValue(answer);
  renderToStaticMarkup(<Probe />);
  const onDone = vi.fn();
  const ops = [{ op: "set_view_layout" as const, view: VIEW, nodes: [], remove: [] }];
  probe.hook?.send({ ops, summary: "x", revision: "r1", onDone });
  expect(state.mutateAsync).toHaveBeenCalledWith({ ops, summary: "x", revision: "r1" });
  await new Promise((resolve) => setTimeout(resolve, 0));
  return onDone.mock.calls;
}

describe("配置の編集の終わり", () => {
  beforeEach(() => state.mutateAsync.mockReset());

  it("書かれたら、設計が変わったと知らせる", async () => {
    const changed = [{ path: "view/electrical.toml" }];
    expect(await doneAfter(Promise.resolve({ changed }))).toEqual([[true]]);
  });

  it("弾かれたときも、いまの設計と同じで何も書かれなかったときも、変わらなかったと知らせる", async () => {
    expect(await doneAfter(Promise.reject(new Error("409")))).toEqual([[false]]);
    expect(await doneAfter(Promise.resolve({ changed: [] }))).toEqual([[false]]);
  });
});
