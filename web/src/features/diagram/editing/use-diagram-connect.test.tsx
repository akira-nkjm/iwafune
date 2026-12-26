import { renderToStaticMarkup } from "react-dom/server";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DesignView } from "@/api/types";
import { fixture } from "@/test/fixture";
import { flowEdges } from "../canvas/flow";
import type { DiagramLayout } from "../layout/geometry";
import { buildModel, cardNodeId, type DiagramModel } from "../model";
import { useDiagramConnect } from "./use-diagram-connect";

const state = vi.hoisted(() => ({ mutate: vi.fn() }));
vi.mock("@/api/ops", () => ({ useApplyOps: () => ({ mutate: state.mutate }) }));
const toastError = vi.hoisted(() => vi.fn());
vi.mock("sonner", () => ({ toast: { error: toastError, message: vi.fn() } }));

beforeEach(() => {
  state.mutate.mockClear();
  toastError.mockClear();
});

type Hook = ReturnType<typeof useDiagramConnect>;
const probe = vi.hoisted(() => ({ hook: undefined as unknown }));

function Probe({ model, design }: { model: DiagramModel; design: DesignView }) {
  probe.hook = useDiagramConnect(model, design);
  return null;
}

function connect(d: DesignView) {
  const model = buildModel(d, { layers: new Set(["power", "signal"]), mergeSiblings: false });
  renderToStaticMarkup(<Probe model={model} design={d} />);
  return { hook: probe.hook as Hook, model };
}

/** 部品のポートのハンドル ID（カードの端子） */
function handle(model: ReturnType<typeof connect>["model"], part: string, port: string) {
  return model.cards.find((c) => c.id === cardNodeId(part))?.ports.find((p) => p.port === port)?.id;
}

describe("ハンドルの接続", () => {
  it("ネット付きの端子どうしは新しいネットを作らず、別ネットなら拒否する", () => {
    // RW_X.PWR（P12V）→ RW_X 以外の部品の、別ネットの端子
    const { hook, model } = connect(fixture);
    const owner = fixture.parts.find(
      (p) => p.id !== "RW_X" && p.ports.some((x) => x.net === "CAN"),
    );
    const target = owner?.ports.find((x) => x.net === "CAN");
    if (!owner || !target) throw new Error("fixture");
    hook.onConnect({
      source: cardNodeId("RW_X"),
      target: cardNodeId(owner.id),
      sourceHandle: handle(model, "RW_X", "PWR") ?? null,
      targetHandle: handle(model, owner.id, target.id) ?? null,
    });
    expect(state.mutate).not.toHaveBeenCalled();
    expect(hook.pending).toBeNull();
    expect(toastError).toHaveBeenCalledTimes(1);
  });
});

describe("線を消す", () => {
  it("消した線を描いたときの端子を切り離す。図が変わって、同じ ID が別の線を指していても", () => {
    const { hook, model } = connect(fixture);
    const [first, other] = model.edges.filter((e) => e.detach);
    if (!first || !other) throw new Error("fixture");
    const layout = { boxes: new Map(), ports: new Map(), routes: new Map(), labels: new Map() };
    const before = { ...model, edges: [{ ...other, id: first.id }] };
    const [drawn] = flowEdges(before, layout as unknown as DiagramLayout, new Map());
    if (!drawn) throw new Error("edge");
    hook.onEdgesDelete([{ ...drawn, data: { ...drawn.data, revision: "r1" } }]);
    expect(state.mutate).toHaveBeenCalledTimes(1);
    expect(state.mutate.mock.calls[0]?.[0]).toMatchObject({
      ops: [{ op: "set_port", ...other.detach, net: null }],
      revision: "r1",
    });
  });
});
