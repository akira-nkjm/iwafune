import "@xyflow/react/dist/style.css";
import { useQuery } from "@tanstack/react-query";
import {
  Background,
  Controls,
  type Edge,
  Handle,
  type Node,
  type NodeProps,
  Position,
  ReactFlow,
} from "@xyflow/react";
import { useMemo, useState } from "react";
import { useEnumLabel } from "@/api/labels";
import { q } from "@/api/queries";
import type { DesignView, RequirementText, RequirementView, Verdict } from "@/api/types";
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
  type GraphNodeKind,
  requirementNodeId,
  verifyKey,
} from "./requirement-graph";

const COLUMN_W = 300;
const ROW_H = 80;

type NodeData = {
  kind: GraphNodeKind;
  title: string;
  sub?: string;
  verdict?: Verdict | null;
  dim: boolean;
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
      <Handle type="target" position={Position.Left} className="!bg-ink-4" />
      <div className="flex items-start justify-between gap-2">
        <span className="min-w-0 break-words font-medium font-mono text-[12px]">{data.title}</span>
        {data.verdict && <VerdictPill verdict={data.verdict} />}
      </div>
      {data.sub && <div className="mt-0.5 line-clamp-1 text-ink-3 text-xs">{data.sub}</div>}
      <Handle type="source" position={Position.Right} className="!bg-ink-4" />
    </div>
  );
}

function GraphHeader({ data }: NodeProps<Node<{ text: string }>>) {
  return <div className="w-60 font-medium text-ink-3 text-xs">{data.text}</div>;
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
  const graph = useMemo(() => buildRequirementGraph(requirements), [requirements]);
  const verdicts = useMemo(
    () => new Map((report?.rows ?? []).map((row) => [row.id, row.verdict])),
    [report],
  );
  const byId = useMemo(() => new Map(requirements.map((r) => [r.id, r])), [requirements]);
  const lit = useMemo(() => (chosen ? connectedTo(graph, chosen) : null), [graph, chosen]);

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
      position: { x: n.column * COLUMN_W, y: n.row * ROW_H },
      draggable: false,
      data: {
        kind: n.kind,
        title,
        sub: r && r.label !== r.id ? r.label : r && localized(r.statement, r.statement_en),
        verdict: r ? verdicts.get(r.id) : undefined,
        dim: lit !== null && !lit.has(n.id),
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
  const headers: Node<{ text: string }>[] = heads.map((h) => ({
    id: `header:${h.column}`,
    type: "header",
    position: { x: h.column * COLUMN_W, y: -44 },
    draggable: false,
    selectable: false,
    data: { text: h.text },
  }));
  const edges: Edge[] = graph.edges.map((e) => {
    const on = lit === null || (lit.has(e.from) && lit.has(e.to));
    return {
      id: e.id,
      source: e.from,
      target: e.to,
      animated: lit !== null && on,
      style: { opacity: on ? 1 : 0.15, strokeWidth: lit !== null && on ? 2 : 1 },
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
      <div
        className="h-[calc(100vh-21rem)] min-h-96 rounded-md border border-line"
        data-testid="requirement-graph"
      >
        <ReactFlow
          nodes={[...headers, ...nodes]}
          edges={edges}
          nodeTypes={nodeTypes}
          nodesDraggable={false}
          nodesConnectable={false}
          defaultViewport={{ x: 24, y: 64, zoom: 0.85 }}
          panOnScroll
          zoomOnDoubleClick={false}
          minZoom={0.2}
          proOptions={{ hideAttribution: true }}
          onNodeClick={(_, n) => setChosen((c) => (c === n.id ? null : n.id))}
          onNodeDoubleClick={(_, n) => {
            const id = n.id.startsWith(requirementNodeId(""))
              ? n.id.slice("requirement:".length)
              : null;
            const r = id ? byId.get(id) : undefined;
            if (r) onEdit(r.text);
          }}
          onPaneClick={() => setChosen(null)}
        >
          <Background gap={20} size={1} />
          <Controls showInteractive={false} />
        </ReactFlow>
      </div>
      <p className="text-ink-3 text-xs">{t.graphHint}</p>
    </div>
  );
}
