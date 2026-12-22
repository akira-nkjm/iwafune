import "@xyflow/react/dist/style.css";
import { useQuery } from "@tanstack/react-query";
import {
  Background,
  type Connection,
  Controls,
  type Edge,
  Handle,
  type Node,
  type NodeProps,
  Position,
  ReactFlow,
} from "@xyflow/react";
import { useMemo, useState } from "react";
import { toast } from "sonner";
import { useEnumLabel } from "@/api/labels";
import { useApplyOps } from "@/api/ops";
import { q } from "@/api/queries";
import type { DesignView, Op, RequirementText, RequirementView, Verdict } from "@/api/types";
import { localized, useT } from "@/i18n";
import { Empty } from "@/kit/feedback/Empty";
import { SkeletonTable } from "@/kit/feedback/Loading";
import { type QueryLike, QueryState } from "@/kit/feedback/QueryState";
import { VerdictPill } from "@/kit/status/VerdictPill";
import { cn } from "@/lib/cn";
import { Button } from "@/ui/button";
import {
  buildRequirementGraph,
  connectedTo,
  edgeSide,
  focusGraph,
  type GraphNodeKind,
  relations,
  requirementNodeId,
  verifyKey,
} from "./requirement-graph";

const COLUMN_W = 300;
/** 選んだカードから見た線の色: 依存している側（上流）は青、依存されている側（下流）はオレンジ */
const SIDE_COLOR = { up: "var(--color-cat-blue)", down: "var(--color-cat-orange)" } as const;
const ROW_H = 80;
/** 縦向き: 層（列）の間隔と、層の中のカードの間隔 */
const LAYER_H = 130;
const SLOT_W = 270;

type NodeData = {
  kind: GraphNodeKind;
  title: string;
  sub?: string;
  verdict?: Verdict | null;
  dim: boolean;
  vertical: boolean;
  chosen: boolean;
};

const KIND_STYLE: Record<GraphNodeKind, string> = {
  source: "border-dashed bg-panel-2",
  requirement: "bg-panel",
  verify: "bg-panel-2",
};

function GraphCard({ data }: NodeProps<Node<NodeData>>) {
  return (
    <div
      className={cn(
        "w-60 rounded-md border px-3 py-2 text-[13px] shadow-sm transition-opacity",
        KIND_STYLE[data.kind],
        data.chosen ? "border-accent ring-2 ring-accent/40" : "border-line",
        data.dim && "opacity-30",
      )}
    >
      <Handle
        type="target"
        position={data.vertical ? Position.Top : Position.Left}
        className="!bg-ink-4"
      />
      <div className="flex items-start justify-between gap-2">
        <span className="min-w-0 break-words font-medium font-mono text-[12px]">{data.title}</span>
        {data.verdict && <VerdictPill verdict={data.verdict} />}
      </div>
      {data.sub && <div className="mt-0.5 line-clamp-1 text-ink-3 text-xs">{data.sub}</div>}
      <Handle
        type="source"
        position={data.vertical ? Position.Bottom : Position.Right}
        className="!bg-ink-4"
      />
    </div>
  );
}

function GraphHeader({ data }: NodeProps<Node<{ text: string; vertical: boolean }>>) {
  return (
    <div className={cn("font-medium text-ink-3 text-xs", data.vertical ? "w-32" : "w-60")}>
      {data.text}
    </div>
  );
}

const nodeTypes = { card: GraphCard, header: GraphHeader };

/**
 * 要求のグラフ: 出典 | 要求（親から子へ深さ順）| 確かめる先（解析・バジェット）。
 * クリックで上下のつながりを強調し、ダブルクリックで編集を開く。判定は適合表（`GET /requirements/compliance`）の行の判定
 */
export function RequirementGraphTab({
  design,
  onEdit,
}: {
  design: QueryLike<DesignView>;
  onEdit: (text: RequirementText) => void;
}) {
  const t = useT().requirements;
  return (
    <QueryState query={design} skeleton={<SkeletonTable rows={6} cols={5} />}>
      {(d) =>
        d.requirements.length === 0 ? (
          <Empty>{t.empty}</Empty>
        ) : (
          <Graph requirements={d.requirements} onEdit={onEdit} />
        )
      }
    </QueryState>
  );
}

function Graph({
  requirements,
  onEdit,
}: {
  requirements: RequirementView[];
  onEdit: (text: RequirementText) => void;
}) {
  const t = useT().requirements;
  const label = useEnumLabel();
  const compliance = useQuery(q.compliance());
  const { data: report, refetch: again } = compliance;
  const common = useT().common;
  const [chosen, setChosen] = useState<string | null>(null);
  const apply = useApplyOps();
  const [focus, setFocus] = useState(false);
  /** 選んだ線（edges は props で渡すので、選択の状態はここで持つ） */
  const [pickedEdge, setPickedEdge] = useState<string | null>(null);
  // 向き: 横（左が上位）か縦（上が上位）か
  const [vertical, setVertical] = useState(false);
  const full = useMemo(() => buildRequirementGraph(requirements), [requirements]);
  // 絞り込み: 選んだカードとその上下のつながりだけを、行を詰めて出す（選択が無ければ全体）
  const focused = focus && chosen !== null && full.nodes.some((n) => n.id === chosen);
  const graph = useMemo(
    () => (focused && chosen ? focusGraph(full, chosen) : full),
    [full, focused, chosen],
  );
  const verdicts = useMemo(
    () => new Map((report?.rows ?? []).map((row) => [row.id, row.verdict])),
    [report],
  );
  const byId = useMemo(() => new Map(requirements.map((r) => [r.id, r])), [requirements]);
  const lit = useMemo(() => (chosen ? connectedTo(graph, chosen) : null), [graph, chosen]);
  const rel = useMemo(() => (chosen ? relations(graph, chosen) : null), [graph, chosen]);

  /**
   * 子の親の一覧を書き換える（`child → 新しい親の一覧`。空なら欄を外す）。要求の `derives_from` だけを `SetRecordField` で
   * 送るので、対象は要求に決まり（同名の部品とは混ざらない）、ほかの欄に既存の誤りがあっても親子だけを直せる。
   * 複数の子は 1 回の送信にまとめる（別々に送ると、2 件目以降が版ずれで弾かれる）。書き方の検査は service と dry_run が行う。
   */
  const writeParents = (updates: Map<string, string[]>) => {
    if (updates.size === 0) return;
    const ops: Op[] = [...updates].map(([id, parents]) => ({
      op: "set_record_field",
      record: "requirements",
      id,
      field: "derives_from",
      value: parents.length > 0 ? { type: "list", value: parents } : null,
    }));
    const summary = t.graphSummary([...updates.keys()].join(", "));
    apply.mutate({ ops, summary });
  };
  /** ノードの ID → 要求の ID（要求のノードでなければ null） */
  const requirementOf = (nodeId: string) =>
    nodeId.startsWith("requirement:") ? nodeId.slice("requirement:".length) : null;
  const connect = (c: Connection) => {
    const parent = requirementOf(c.source);
    const child = requirementOf(c.target);
    const view = child ? byId.get(child) : undefined;
    if (!(parent && child && view) || parent === child) return;
    if (view.derives_from.includes(parent)) return;
    // 子から親をたどって届くなら、つなぐと循環になる（確定前に断る。service の検査も同じ規則）
    if (relations(full, c.target).down.has(c.source)) {
      toast.error(t.graphCycle(parent, child));
      return;
    }
    writeParents(new Map([[child, [...view.derives_from, parent]]]));
  };
  const disconnect = (gone: Edge[]) => {
    const remaining = new Map<string, string[]>();
    for (const e of gone) {
      const parent = requirementOf(e.source);
      const child = requirementOf(e.target);
      const view = child ? byId.get(child) : undefined;
      if (!(parent && child && view)) continue;
      remaining.set(
        child,
        (remaining.get(child) ?? view.derives_from).filter((p) => p !== parent),
      );
    }
    setPickedEdge(null);
    writeParents(remaining);
  };

  const nodes: Node<NodeData>[] = graph.nodes.map((n) => {
    const r = n.requirement ? byId.get(n.requirement) : undefined;
    const sample = requirements.find((x) => verifyKey(x) === n.id.replace(/^verify:/, ""));
    const title =
      n.kind === "requirement"
        ? (r?.id ?? "")
        : n.kind === "source"
          ? n.id.replace(/^source:/, "")
          : sample?.verify.budget
            ? t.budgetOf(label("budget_kind", sample.verify.budget))
            : (sample?.verify.analysis ?? "");
    return {
      id: n.id,
      type: "card",
      position: vertical
        ? { x: n.row * SLOT_W, y: n.column * LAYER_H }
        : { x: n.column * COLUMN_W, y: n.row * ROW_H },
      draggable: false,
      data: {
        kind: n.kind,
        title,
        sub: r && r.label !== r.id ? r.label : r && localized(r.statement, r.statement_en),
        verdict: r ? verdicts.get(r.id) : undefined,
        dim: lit !== null && !lit.has(n.id),
        vertical,
        chosen: n.id === chosen,
      },
    };
  });
  // 列の見出し（出典 | 要求 | 確かめる先）。要求の列は最初の 1 列だけに付ける
  const columns = Math.max(...graph.nodes.map((n) => n.column), 0);
  const heads: { column: number; text: string }[] = [
    { column: 0, text: t.source },
    { column: 1, text: t.graphRequirements },
  ];
  if (graph.nodes.some((n) => n.kind === "verify")) heads.push({ column: columns, text: t.verify });
  const headers: Node<{ text: string; vertical: boolean }>[] = heads.map((h) => ({
    id: `header:${h.column}`,
    type: "header",
    position: vertical
      ? { x: -150, y: h.column * LAYER_H + 12 }
      : { x: h.column * COLUMN_W, y: -44 },
    draggable: false,
    selectable: false,
    data: { text: h.text, vertical },
  }));
  const edges: Edge[] = graph.edges.map((e) => {
    const side = chosen && rel ? edgeSide(rel, chosen, e) : null;
    const on = lit === null || side !== null;
    return {
      id: e.id,
      source: e.from,
      target: e.to,
      // 親子の線だけが消せる（出典・確かめる先の線は、要求の別の欄の編集）
      selected: e.id === pickedEdge,
      deletable: requirementOf(e.from) !== null && requirementOf(e.to) !== null,
      animated: side !== null,
      style: {
        opacity: on ? 1 : 0.12,
        strokeWidth: side || e.id === pickedEdge ? 2.5 : 1,
        ...(e.id === pickedEdge ? { strokeDasharray: "6 3" } : {}),
        ...(side ? { stroke: SIDE_COLOR[side] } : {}),
      },
    };
  });
  return (
    <div className="flex flex-col gap-2">
      {compliance.isPending && (
        <p role="status" className="text-ink-3 text-xs">
          {t.graphVerdictsLoading}
        </p>
      )}
      {compliance.error && (
        <p role="alert" className="flex items-center gap-2 text-ink-3 text-xs">
          {t.graphVerdictsFailed}
          <Button size="sm" variant="outline" onClick={() => void again()}>
            {common.retry}
          </Button>
        </p>
      )}
      <div className="flex flex-wrap items-center gap-3 text-xs">
        <Button
          size="sm"
          variant={focused ? "default" : "outline"}
          aria-pressed={focused}
          disabled={chosen === null}
          onClick={() => setFocus((f) => !f)}
        >
          {t.graphFocus}
        </Button>
        <Button
          size="sm"
          variant="outline"
          aria-pressed={vertical}
          onClick={() => setVertical((v) => !v)}
        >
          {vertical ? t.graphHorizontal : t.graphVertical}
        </Button>
        <span className="flex items-center gap-1 text-ink-3">
          <span className="inline-block h-0.5 w-5" style={{ background: SIDE_COLOR.up }} />
          {t.graphUp}
        </span>
        <span className="flex items-center gap-1 text-ink-3">
          <span className="inline-block h-0.5 w-5" style={{ background: SIDE_COLOR.down }} />
          {t.graphDown}
        </span>
      </div>
      <div
        className="h-[calc(100vh-21rem)] min-h-96 rounded-md border border-line"
        data-testid="requirement-graph"
      >
        <ReactFlow
          nodes={[...headers, ...nodes]}
          edges={edges}
          nodeTypes={nodeTypes}
          nodesDraggable={false}
          nodesConnectable
          isValidConnection={(c) =>
            requirementOf(c.source) !== null && requirementOf(c.target) !== null
          }
          onConnect={connect}
          onEdgesDelete={disconnect}
          deleteKeyCode={["Delete", "Backspace"]}
          key={vertical ? "vertical" : "horizontal"}
          defaultViewport={vertical ? { x: 230, y: 24, zoom: 0.8 } : { x: 24, y: 64, zoom: 0.85 }}
          panOnScroll
          zoomOnDoubleClick={false}
          minZoom={0.2}
          proOptions={{ hideAttribution: true }}
          onEdgeClick={(_, e) => {
            setPickedEdge(e.id);
          }}
          onNodeClick={(_, n) => setChosen((c) => (c === n.id ? null : n.id))}
          onNodeDoubleClick={(_, n) => {
            const id = n.id.startsWith(requirementNodeId(""))
              ? n.id.slice("requirement:".length)
              : null;
            const r = id ? byId.get(id) : undefined;
            if (r) onEdit(r.text);
          }}
          onPaneClick={() => {
            setChosen(null);
            setPickedEdge(null);
          }}
        >
          <Background gap={20} size={1} />
          <Controls showInteractive={false} />
        </ReactFlow>
      </div>
      <p className="text-ink-3 text-xs">{t.graphHint}</p>
    </div>
  );
}
