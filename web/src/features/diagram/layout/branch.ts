import type { DiagramModel } from "../model";
import { type DiagramLayout, JUNCTION_ANCHOR, type Pt } from "./geometry";
import { tidyRoute } from "./routes";

/** 点 `a` から見た点 `b` の向き（線は縦か横だけを通る） */
const heading = (a: Pt, b: Pt) => `${Math.sign(b.x - a.x)},${Math.sign(b.y - a.y)}`;
const same = (a: Pt, b: Pt) => a.x === b.x && a.y === b.y;
const distance = (a: Pt, b: Pt) => Math.abs(a.x - b.x) + Math.abs(a.y - b.y);

/** 同じ点から出る 2 本の経路が、いっしょに通る初めの部分 */
function sharedStart(a: readonly Pt[], b: readonly Pt[]): Pt[] {
  const out = a.slice(0, 1);
  for (let i = 1; ; i++) {
    const [from, p, q] = [out[i - 1], a[i], b[i]];
    if (!from || !p || !q || heading(from, p) !== heading(from, q)) return out;
    if (!same(p, q)) return [...out, distance(from, p) < distance(from, q) ? p : q];
    out.push(p);
  }
}

/** 経路 `route` の初めの `trunk` を除いた残り（`trunk` の終わりの点から始まる） */
function withoutStart(route: readonly Pt[], trunk: readonly Pt[]): Pt[] {
  const end = trunk.at(-1) as Pt;
  const rest = route.slice(trunk.length - 1);
  return tidyRoute([end, ...(rest[0] && same(rest[0], end) ? rest.slice(1) : rest)]);
}

/**
 * 1 点から出る経路（どれもその点から始まる）の始まりを、線が実際に枝分かれする所（3 方向以上に線が出る所）まで、
 * 線に沿って移す。描かれる線の形は変わらない（ほかの経路と反対へ出る経路は、移した分だけ長くなる）。
 */
export function slideToBranch(routes: readonly Pt[][]): Pt[][] {
  let out = [...routes];
  // どの回も、いっしょに出る経路が短くなるか、3 方向以上に分かれて終わる
  for (;;) {
    const groups = new Map<string, Pt[][]>();
    for (const r of out) {
      const [a, b] = r;
      if (!a || !b) return out;
      groups.set(heading(a, b), [...(groups.get(heading(a, b)) ?? []), r]);
    }
    if (groups.size === 0 || groups.size > 2) return out;
    const together = [...groups.values()].reduce((a, b) => (b.length > a.length ? b : a));
    if (together.length < 2) return out;
    const trunk = together.reduce<Pt[]>((t, r) => sharedStart(t, r), together[0] ?? []);
    const end = trunk.at(-1) as Pt;
    // 枝分かれする前に端子に着く経路があれば、そこから先へは移せない
    if (trunk.length < 2 || together.some((r) => same(r.at(-1) as Pt, end))) return out;
    const back = trunk.toReversed();
    out = out.map((r) =>
      together.includes(r) ? withoutStart(r, trunk) : tidyRoute([...back, ...r.slice(1)]),
    );
    if (groups.size === 2) return out;
  }
}

/** ジャンクションを、引いた線が実際に枝分かれする所へ移す（`layout` の位置と経路を書き換える） */
export function settleJunctions(model: DiagramModel, layout: DiagramLayout): void {
  for (const j of model.junctions) {
    const [at, box] = [layout.absolute.get(j.id), layout.boxes.get(j.id)];
    // ジャンクションから出る向きにそろえた経路
    const mine = model.edges.flatMap((e) => {
      const route = layout.routes.get(e.id);
      if (!route || (e.source.node !== j.id && e.target.node !== j.id)) return [];
      const flip = e.source.node !== j.id;
      return [{ id: e.id, flip, route: flip ? route.toReversed() : route }];
    });
    // 経路が見つからず端どうしをつないだだけの線があれば、形が当てにならないので動かさない
    if (!at || !box || mine.some((m) => layout.unrouted?.has(m.id))) continue;
    const moved = slideToBranch(mine.map((m) => m.route));
    const start = moved[0]?.[0];
    if (!start) continue;
    mine.forEach((m, i) => {
      const route = moved[i] as Pt[];
      layout.routes.set(m.id, m.flip ? route.toReversed() : route);
    });
    const to = { x: start.x - JUNCTION_ANCHOR.x, y: start.y - JUNCTION_ANCHOR.y };
    layout.absolute.set(j.id, to);
    layout.boxes.set(j.id, { ...box, x: box.x + to.x - at.x, y: box.y + to.y - at.y });
  }
}
