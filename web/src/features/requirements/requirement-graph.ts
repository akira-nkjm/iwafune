import type { RequirementView } from "@/api/types";

/** グラフの列: 出典 | 要求（親から子へ深さ順）| 確かめる先（解析・バジェット） */
export type GraphNodeKind = "source" | "requirement" | "verify";

export type GraphNode = {
  id: string;
  kind: GraphNodeKind;
  /** 列（0 = 出典、1 + 深さ = 要求、最後 = 確かめる先） */
  column: number;
  /** 列の中の行 */
  row: number;
  /** 要求のとき、その ID（出典・確かめる先は null） */
  requirement: string | null;
};

export type GraphEdge = { id: string; from: string; to: string };

export type RequirementGraph = { nodes: GraphNode[]; edges: GraphEdge[] };

export const sourceNodeId = (id: string) => `source:${id}`;
export const requirementNodeId = (id: string) => `requirement:${id}`;
export const verifyNodeId = (key: string) => `verify:${key}`;

/** 確かめる先のノードの名前（バジェット、または解析の ID。判定のキーまでは分けず、同じ解析は 1 つにまとめる）。無ければ null */
export function verifyKey(r: RequirementView): string | null {
  if (r.verify.budget) return `budget:${r.verify.budget}`;
  if (r.verify.analysis) return r.verify.analysis;
  return null;
}

/**
 * 各要求の深さ（親の無い要求は 0、子は親の最も深いもの + 1）。親が見つからない・循環しているときも終わる
 * （循環は `fune check` の `requirement.derives_cycle` が誤りにするので、ここでは辿れるところまでで打ち切る）。
 */
export function requirementDepths(reqs: RequirementView[]): Map<string, number> {
  const byId = new Map(reqs.map((r) => [r.id, r]));
  const depths = new Map<string, number>();
  const visit = (id: string, path: Set<string>): number => {
    const known = depths.get(id);
    if (known !== undefined) return known;
    const parents = (byId.get(id)?.derives_from ?? []).filter((p) => byId.has(p) && !path.has(p));
    path.add(id);
    const depth = parents.length === 0 ? 0 : 1 + Math.max(...parents.map((p) => visit(p, path)));
    path.delete(id);
    depths.set(id, depth);
    return depth;
  };
  for (const r of reqs) visit(r.id, new Set());
  return depths;
}

/** 要求の一覧 → ノードと辺（出典 → 要求、親 → 子、要求 → 確かめる先）。並びは入力の順（ID 順） */
export function buildRequirementGraph(reqs: RequirementView[]): RequirementGraph {
  const depths = requirementDepths(reqs);
  const known = new Set(reqs.map((r) => r.id));
  const maxDepth = Math.max(0, ...depths.values());
  const verifyColumn = maxDepth + 2;
  const rows = new Map<number, number>();
  const nodes: GraphNode[] = [];
  const edges: GraphEdge[] = [];
  const seen = new Set<string>();
  const place = (id: string, kind: GraphNodeKind, column: number, requirement: string | null) => {
    if (seen.has(id)) return;
    seen.add(id);
    const row = rows.get(column) ?? 0;
    rows.set(column, row + 1);
    nodes.push({ id, kind, column, row, requirement });
  };
  const link = (from: string, to: string) => edges.push({ id: `${from}->${to}`, from, to });
  // 要求は深さの浅い順（同じ深さでは入力の順）に置き、列の中で上から並べる
  const ordered = [...reqs].sort((a, b) => (depths.get(a.id) ?? 0) - (depths.get(b.id) ?? 0));
  for (const r of ordered)
    place(requirementNodeId(r.id), "requirement", 1 + (depths.get(r.id) ?? 0), r.id);
  for (const r of reqs) {
    if (r.source) {
      place(sourceNodeId(r.source), "source", 0, null);
      link(sourceNodeId(r.source), requirementNodeId(r.id));
    }
    for (const p of new Set(r.derives_from)) {
      if (known.has(p) && p !== r.id) link(requirementNodeId(p), requirementNodeId(r.id));
    }
    const key = verifyKey(r);
    if (key) {
      place(verifyNodeId(key), "verify", verifyColumn, null);
      link(requirementNodeId(r.id), verifyNodeId(key));
    }
  }
  return { nodes, edges };
}

/** `id` から辺をさかのぼった先と、たどった先（自分も含む）。クリックしたノードの上下のつながりを強調する */
export function connectedTo(graph: RequirementGraph, id: string): Set<string> {
  const out = new Set([id]);
  for (const dir of ["up", "down"] as const) {
    const stack = [id];
    const done = new Set<string>();
    while (stack.length > 0) {
      const at = stack.pop() ?? "";
      if (done.has(at)) continue;
      done.add(at);
      for (const e of graph.edges) {
        const next = dir === "up" ? (e.to === at ? e.from : null) : e.from === at ? e.to : null;
        if (next) {
          out.add(next);
          stack.push(next);
        }
      }
    }
  }
  return out;
}
