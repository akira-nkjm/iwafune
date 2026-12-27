import type { DiagramModel } from "../model";
import { aspectMiss, type DiagramLayout, extentOf, type Pt, type Size } from "./geometry";
import { besideOrBelow } from "./grid";
import { endNameBoxes, overlaps } from "./labels";

/** 線の混み具合（自動配置の候補を比べるための値） */
export interface LineStats {
  /** 線どうしの交差の数（同じ端子から出る線・同じネットの線どうしは、つながっているので数えない） */
  crossings: number;
  /** 線どうしが同じ所を平行に重なって走る区間の数（同じ端子・同じネットの線どうしは幹の共有なので数えない） */
  overlaps: number;
  /** 折れの数の合計 */
  bends: number;
  /** 線の長さの合計 [px] */
  length: number;
}

type Segment = { a: Pt; b: Pt; edge: string };

/** 水平の線分と垂直の線分が、どちらの端でもない所で交わるか */
function crosses(h: Segment, v: Segment): boolean {
  const [x0, x1] = [Math.min(h.a.x, h.b.x), Math.max(h.a.x, h.b.x)];
  const [y0, y1] = [Math.min(v.a.y, v.b.y), Math.max(v.a.y, v.b.y)];
  return v.a.x > x0 && v.a.x < x1 && h.a.y > y0 && h.a.y < y1;
}

/** 2 本の線が端子かネットを共有するか（つながっているので、交差・重なりに数えない） */
function connected(model: DiagramModel): (a: string, b: string) => boolean {
  const ends = new Map(
    model.edges.map((e) => [
      e.id,
      [e.source.port ?? e.source.node, e.target.port ?? e.target.node],
    ]),
  );
  const nets = new Map(model.edges.map((e) => [e.id, e.nets]));
  return (a, b) => {
    const [as, at] = ends.get(a) ?? [];
    const [bs, bt] = ends.get(b) ?? [];
    const na = nets.get(a) ?? [];
    return as === bs || at === bt || (nets.get(b) ?? []).some((n) => na.includes(n));
  };
}

/** 経路を水平と垂直の線分に分ける */
function segmentsOf(routes: ReadonlyMap<string, Pt[]>): {
  horizontal: Segment[];
  vertical: Segment[];
} {
  const horizontal: Segment[] = [];
  const vertical: Segment[] = [];
  for (const [edge, pts] of routes)
    pts.slice(1).forEach((b, i) => {
      const a = pts[i] as Pt;
      if (a.y === b.y && a.x !== b.x) horizontal.push({ a, b, edge });
      else if (a.x === b.x && a.y !== b.y) vertical.push({ a, b, edge });
    });
  return { horizontal, vertical };
}

/** 交わる線の組（水平の線分と垂直の線分の組ごとに 1 つ。つながっている線どうしは除く） */
function crossingPairs(
  model: DiagramModel,
  { horizontal, vertical }: ReturnType<typeof segmentsOf>,
): [string, string][] {
  const shareEnd = connected(model);
  return horizontal.flatMap((h) =>
    vertical
      .filter((v) => h.edge !== v.edge && !shareEnd(h.edge, v.edge) && crosses(h, v))
      .map((v): [string, string] => [h.edge, v.edge]),
  );
}

/** ほかの線と交わる線の ID（数え方は lineStats の交差と同じ） */
export const crossingEdges = (
  model: DiagramModel,
  routes: ReadonlyMap<string, Pt[]>,
): Set<string> => new Set(crossingPairs(model, segmentsOf(routes)).flat());

/** 自動配置の結果の、線の交差・折れ・長さ */
export function lineStats(model: DiagramModel, layout: DiagramLayout): LineStats {
  const shareEnd = connected(model);
  let bends = 0;
  let length = 0;
  for (const pts of layout.routes.values()) {
    bends += Math.max(0, pts.length - 2);
    pts.slice(1).forEach((b, i) => {
      const a = pts[i] as Pt;
      length += Math.abs(b.x - a.x) + Math.abs(b.y - a.y);
    });
  }
  const { horizontal, vertical } = segmentsOf(layout.routes);
  const crossings = crossingPairs(model, { horizontal, vertical }).length;
  let overlaps = 0;
  for (const segs of [horizontal, vertical])
    for (const [i, a] of segs.entries())
      for (const b of segs.slice(i + 1))
        if (a.edge !== b.edge && !shareEnd(a.edge, b.edge) && collinear(a, b)) overlaps++;
  return { crossings, overlaps, bends, length };
}

/**
 * 線が、両端と関係の無い枠（サブシステム・グループ・組立品）の中を通る数（線 × 枠の組）。
 * 両端が入っている枠（祖先）は数えない。枠の中を 1 点でも通れば 1 と数える。
 */
export function frameCrossings(model: DiagramModel, layout: DiagramLayout): number {
  const parentOf = new Map<string, string | null>([
    ...model.containers.map((c): [string, string | null] => [c.id, c.parent]),
    ...model.cards.map((c): [string, string | null] => [c.id, c.parent]),
    ...model.junctions.map((j): [string, string | null] => [j.id, j.parent]),
  ]);
  const chain = (id: string) => {
    const out = new Set<string>([id]);
    for (let p = parentOf.get(id) ?? null; p && !out.has(p); p = parentOf.get(p) ?? null)
      out.add(p);
    return out;
  };
  const frames = [
    ...model.containers.map((c) => c.id),
    ...model.cards.filter((c) => c.assembly).map((c) => c.id),
  ].flatMap((id) => {
    const p = layout.absolute.get(id);
    const b = layout.boxes.get(id);
    return p && b ? [{ id, x0: p.x, y0: p.y, x1: p.x + b.width, y1: p.y + b.height }] : [];
  });
  let n = 0;
  for (const e of model.edges) {
    const pts = layout.routes.get(e.id);
    if (!pts) continue;
    const own = new Set([...chain(e.source.node), ...chain(e.target.node)]);
    for (const f of frames) {
      if (own.has(f.id)) continue;
      const inside = pts.slice(1).some((b, i) => {
        const a = pts[i] as Pt;
        return (
          Math.max(a.x, b.x) > f.x0 &&
          Math.min(a.x, b.x) < f.x1 &&
          Math.max(a.y, b.y) > f.y0 &&
          Math.min(a.y, b.y) < f.y1 &&
          (a.x !== b.x ? a.y > f.y0 && a.y < f.y1 : a.x > f.x0 && a.x < f.x1)
        );
      });
      if (inside) n++;
    }
  }
  return n;
}

/** 線の端に書く端子の名前どうしが重なる組の数 */
export function nameOverlaps(model: DiagramModel, layout: DiagramLayout): number {
  const names = endNameBoxes(model.edges, layout.routes);
  return names.reduce((n, a, i) => n + names.slice(i + 1).filter((b) => overlaps(a, b)).length, 0);
}

/** 平行な 2 つの線分が同じ直線の上で 1 px より長く重なるか */
function collinear(a: Segment, b: Segment): boolean {
  const horizontal = a.a.y === a.b.y;
  if (horizontal ? a.a.y !== b.a.y : a.a.x !== b.a.x) return false;
  const lo = (s: Segment) => (horizontal ? Math.min(s.a.x, s.b.x) : Math.min(s.a.y, s.b.y));
  const hi = (s: Segment) => (horizontal ? Math.max(s.a.x, s.b.x) : Math.max(s.a.y, s.b.y));
  return Math.min(hi(a), hi(b)) - Math.max(lo(a), lo(b)) > 1;
}

/**
 * 自動配置の候補を比べる重み。重なり・縦横比のずれ（比の対数の差）・交差・折れ・線の総延長（図の対角線で割る）・
 * 経路が見つからなかった線を足し合わせる。重なりは線が読めなくなるので重く、交差は少ないほうがよいが、折れと長さほど
 * 重くは見ない（交差には飛び越しを描くので読める）。経路の見つからない線は、どの候補よりも悪くする。
 */
export const COST = {
  crossing: 1,
  overlap: 4,
  aspect: 8,
  bend: 0.4,
  length: 1,
  unrouted: 20,
  /** 関係の無い枠の中を通る線 1 本 */
  frame: 1,
  /** 重なって読めない端子の名前 1 組 */
  names: 2,
} as const;

/** 候補の費用（小さいほど読みやすい）。線の無い枠（`unlinked`）を下か右に置いたあとの全体の形で比べる */
export function layoutCost(
  model: DiagramModel,
  layout: DiagramLayout,
  unlinked: readonly Size[],
): number {
  const whole = besideOrBelow(extentOf([...layout.absolute.keys()], layout), unlinked);
  const s = lineStats(model, layout);
  return (
    COST.unrouted * (layout.unrouted?.size ?? 0) +
    COST.frame * frameCrossings(model, layout) +
    COST.names * nameOverlaps(model, layout) +
    COST.crossing * s.crossings +
    COST.overlap * s.overlaps +
    COST.aspect * aspectMiss(whole.width, whole.height) +
    COST.bend * s.bends +
    (COST.length * s.length) / Math.hypot(whole.width, whole.height)
  );
}
