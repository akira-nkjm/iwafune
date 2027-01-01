import type { Edge, Node } from "@xyflow/react";
import type { ViewNodePos } from "@/api/types";
import { uiVar } from "@/lib/tone";
import { samePos } from "../editing/saved";
import type { DiagramLayout } from "../layout/geometry";
import { waypointKey } from "../layout/routes";
import { type DiagramCard, type DiagramModel, ownerOf, viewIdOf } from "../model";

function parentsOf(model: DiagramModel): Map<string, string | null> {
  const m = new Map<string, string | null>();
  for (const c of model.containers) m.set(c.id, c.parent);
  for (const c of model.cards) m.set(c.id, c.parent);
  for (const j of model.junctions) m.set(j.id, j.parent);
  return m;
}

function depth(id: string, parents: Map<string, string | null>): number {
  let n = 0;
  for (let p = parents.get(id) ?? null; p; p = parents.get(p) ?? null) n += 1;
  return n;
}

/**
 * 手で置いたたたんだカードの重なりの順。手で置いた場所は自動配置の線が避けないので、線より手前に出し、開くボタンを
 * 線の当たり判定で塞がない。React Flow は線の順に、枠の中にある端のカードの順を足す（getElevatedEdgeZIndex）。カードの順は
 * 選ぶと 1000 上がるので、その線よりも上になる大きさにする。このカードにつながる線は、足した結果がほかの線と同じ
 * くらい（LINE_Z_TOP）になるように下げる。取っ手（EdgeEditor の EDIT_Z）はこのカードより上
 */
const RAISED_Z = 2000;
const LINE_Z = 5;
const LINE_Z_TOP = 20;
/** React Flow が選んだノードの順に足す大きさ */
const SELECTED_Z = 1000;
/** 分岐点の重なりの順。中を通る組立品のカードと、端のカードを選んで上がった線に隠れず、手で置いたたたんだカードよりは下 */
const JUNCTION_Z = SELECTED_Z + LINE_Z_TOP + 1;
const raised = (c: DiagramCard, saved: ReadonlyMap<string, ViewNodePos>) =>
  c.folded !== undefined && saved.has(viewIdOf(c.id));

/**
 * ノードと、それを囲む枠（親をたどって全部）の手で決めた位置と大きさが、どちらでも同じか。同じ表示モデルなら、ノードの
 * 描く場所はこれだけで決まる（位置は親の枠からの相対なので、枠が変われば同じ位置でも別の場所になる）
 */
export function samePlace(
  model: DiagramModel,
  id: string,
  from: ReadonlyMap<string, ViewNodePos> | undefined,
  to: ReadonlyMap<string, ViewNodePos> | undefined,
): boolean {
  const parents = parentsOf(model);
  for (let p: string | null = id; p; p = parents.get(p) ?? null)
    if (!samePos(from?.get(viewIdOf(p)), to?.get(viewIdOf(p)))) return false;
  return true;
}

/** 表示モデル + 自動配置（+ 保存した位置）→ React Flow のノード。親を子より先に並べる */
export function flowNodes(
  model: DiagramModel,
  layout: DiagramLayout,
  saved: ReadonlyMap<string, ViewNodePos>,
  opts: {
    onResized: (id: string, w: number, h: number) => void;
    onToggleFold?: (group: string) => void;
  },
): Node[] {
  const parents = parentsOf(model);
  // 保存した位置と大きさを優先する。枠（`fit`）は、保存した大きさが自動配置で並べた中身より小さければ中身に合わせて
  // 広げる（自動配置の並べ方が変わったとき、中のカードが枠からはみ出さないように）
  // たたんだカードは、開いたときの枠（組立品）と同じ位置に置く。保存した大きさは開いたときのものなので使わない
  const foldedIds = new Set(model.cards.filter((c) => c.folded).map((c) => c.id));
  const place = (id: string, fit = false) => {
    const s = saved.get(viewIdOf(id));
    const b = layout.boxes.get(id) ?? { x: 0, y: 0, width: 150, height: 52 };
    const size = (stored: number | null | undefined, auto: number) =>
      stored == null ? auto : fit ? Math.max(stored, auto) : stored;
    return {
      position: s ? { x: s.x, y: s.y } : { x: b.x, y: b.y },
      width: size(foldedIds.has(id) ? null : s?.w, b.width),
      height: size(foldedIds.has(id) ? null : s?.h, b.height),
    };
  };
  const byDepth = <T extends { id: string }>(xs: T[]) =>
    [...xs].sort((a, b) => depth(a.id, parents) - depth(b.id, parents));
  const out: Node[] = [];
  // 中（入れ子の枠の中も）にカードがあるもの。無ければたたんでも見た目が変わらない
  const filled = new Set<string>();
  for (const c of model.cards) for (let p = c.parent; p; p = parents.get(p) ?? null) filled.add(p);
  for (const c of model.containers) {
    const p = place(c.id, true);
    out.push({
      id: c.id,
      type: "container",
      ...p,
      style: { width: p.width, height: p.height },
      parentId: c.parent ?? undefined,
      data: {
        container: c,
        onResized: opts.onResized,
        // 中が空の枠はたためない（たたんでも見た目が変わらない）
        onFold: c.parent !== null && filled.has(c.id) ? (opts.onToggleFold ?? null) : null,
      },
      deletable: false,
      zIndex: 0,
    });
  }
  for (const c of model.cards) {
    const p = place(c.id);
    out.push({
      id: c.id,
      type: "card",
      ...p,
      parentId: c.parent ?? undefined,
      deletable: false,
      // たたむと親の枠も小さくなるので、開いた枠の位置のままだと枠の外に出ることがある。枠の中に収めて
      // 描く。保存した位置は変えない（動かさずに開けば、枠は元の場所に戻る）
      ...(c.folded && c.parent ? { extent: "parent" as const } : {}),
      zIndex: raised(c, saved) ? RAISED_Z : 2 + depth(c.id, parents),
      data: {
        card: c,
        selected: false,
        connectable: ownerOf(c) !== null,
        // 中のカードを系ごと隠した組立品はたためない（たたんでも見た目が変わらない）
        onToggleFold: c.folded || (c.assembly && filled.has(c.id)) ? opts.onToggleFold : undefined,
        ports: c.ports.flatMap((port) => {
          const at = layout.ports.get(port.id);
          return at ? [{ ...port, ...at }] : [];
        }),
        loose: c.ports.flatMap((port) => {
          const at = layout.loose?.get(port.id);
          return at ? [{ ...port, ...at }] : [];
        }),
      },
    });
  }
  const colors = new Map(model.edges.flatMap((e) => e.nets.map((net) => [net, e.color] as const)));
  for (const j of model.junctions) {
    out.push({
      id: j.id,
      type: "junction",
      ...place(j.id),
      parentId: j.parent ?? undefined,
      deletable: false,
      data: { net: j.net, color: colors.get(j.net) ?? uiVar.ink3 },
      zIndex: JUNCTION_Z,
    });
  }
  // 組立品の中に枠があることも、枠の中に組立品があることもあるので、種類を混ぜて親を先に並べる
  return byDepth(out);
}

/**
 * 辺。自動配置の経路を使う（交差の飛び越しは RoutedEdge が描くときに入れる）。
 * 端のノード（かその親）を手で決めた位置（`saved`）に置いた辺は、自動配置の経路が合わないので段差の線に戻す。
 */
export function flowEdges(
  model: DiagramModel,
  layout: DiagramLayout,
  saved: ReadonlyMap<string, ViewNodePos>,
): Edge[] {
  const parents = parentsOf(model);
  const inFront = new Set(model.cards.filter((c) => c.parent && raised(c, saved)).map((c) => c.id));
  // 枠の中の分岐点につながる線も、足した結果が分岐点のすぐ下になるように下げる（中央を押すと線でなくネットを選ぶ）
  const framed = new Set(model.junctions.filter((j) => j.parent).map((j) => j.id));
  const stale = (id: string): boolean => {
    for (let p: string | null = id; p; p = parents.get(p) ?? null)
      if (saved.has(viewIdOf(p))) return true;
    return false;
  };
  return model.edges.map((e) => {
    const pts = layout.routes.get(e.id) ?? null;
    const fresh = pts && !stale(e.source.node) && !stale(e.target.node) ? pts : null;
    return {
      id: e.id,
      type: "routed",
      source: e.source.node,
      sourceHandle: e.source.port ?? "j",
      target: e.target.node,
      targetHandle: e.target.port ?? "j",
      zIndex:
        inFront.has(e.source.node) || inFront.has(e.target.node)
          ? LINE_Z_TOP - RAISED_Z
          : framed.has(e.source.node) || framed.has(e.target.node)
            ? LINE_Z_TOP - JUNCTION_Z
            : LINE_Z,
      data: {
        routeKey: waypointKey(e),
        nets: e.nets,
        detach: e.detach,
        // ラベルの位置は自動配置が線と重ならないように取ったもの。同じ端子・同じプロトコルの線は 1 本にだけ付ける
        labelAt: layout.labels.get(e.id),
        points: fresh,
        color: e.color,
        dashed: e.dashed,
        label: layout.labels.has(e.id) ? e.label : null,
        sourceLabel: e.sourceLabel,
        targetLabel: e.targetLabel,
        selected: false,
      },
    };
  });
}
