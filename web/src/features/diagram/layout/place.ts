import type { DiagramModel } from "../model";
import { estimate, wireEnds } from "./estimate";
import { type Margin, NO_MARGIN, type Placement, type Pt, type Size, snapDown } from "./geometry";
import { defaultColumns, type Packing, pack, type Tree } from "./pack";

/** いちばん外の枠どうしのすき間 [px]。枠の間を線がまとまって通る */
const ROOT_GAP = 80;
/** 局所探索の繰り返しの上限（改善が止まればそこで終わる） */
const ROUNDS = 8;
/**
 * いちばん外のものの数がこれより多い図（サブシステムの枠を使わず、部品を平置きした設計）は、探索を打ち切る。
 * 1 回の見積もりは配置の組み直しで根の数に比例し、探す升目の組も根の数の 2 乗なので、打ち切らないと 80 個で 20 秒近くかかる。
 * これ以下の図は今までどおり、打ち切らずに探す。
 */
const LARGE_ROOTS = 24;
/** 大きい図で試す格子の形の数（縦横の差の小さい形から） */
const LARGE_SHAPES = 3;
/** 大きい図で、最初の置き方が 1 つの枠につき試す升目の数（置いた枠に近い空き升目から） */
const SEED_SLOTS = 12;
/** 大きい図で、局所探索が 1 つの格子の形につき見積もりを呼ぶ回数の上限 */
const IMPROVE_EVALS = 1500;

/** 並べ方: 格子の形（行と列）、いちばん外のもの → 格子の升目の番号、中の並べ方 */
export interface Arrangement {
  rows: number;
  cols: number;
  slot: Map<string, number>;
  packing: Packing;
}

/**
 * いちばん外の枠とカードを格子の升目に、中のものは枠ごとの格子に置く。升目の列の幅と行の高さはそこに置いた枠の
 * 大きさ（`margins` の幅を足したもの）の最大で、枠は升目の中ほどに置く。空の列と行は詰める。
 */
export function place(
  tree: Tree,
  arr: Arrangement,
  sizeOf: (id: string) => Size,
  margins: ReadonlyMap<string, Margin> = new Map(),
): Placement {
  const boxes = pack(tree, arr.packing, sizeOf, margins);
  const outer = (id: string, b: Size) => {
    const m = margins.get(id) ?? NO_MARGIN;
    return { m, width: b.width + m.left + m.right, height: b.height + m.top + m.bottom };
  };
  const colW = Array.from({ length: arr.cols }, () => 0);
  const rowH = Array.from({ length: arr.rows }, () => 0);
  for (const [id, s] of arr.slot) {
    const b = boxes.get(id);
    if (!b) continue;
    const c = s % arr.cols;
    const r = Math.floor(s / arr.cols);
    const o = outer(id, b);
    colW[c] = Math.max(colW[c] ?? 0, o.width);
    rowH[r] = Math.max(rowH[r] ?? 0, o.height);
  }
  const starts = (sizes: number[]) => {
    const out: number[] = [];
    let at = 0;
    for (const s of sizes) {
      out.push(at);
      if (s > 0) at += s + ROOT_GAP;
    }
    return out;
  };
  const xs = starts(colW);
  const ys = starts(rowH);
  const absolute = new Map<string, Pt>();
  const walk = (id: string, x: number, y: number) => {
    absolute.set(id, { x, y });
    for (const k of arr.packing.order.get(id) ?? tree.children.get(id) ?? []) {
      const b = boxes.get(k);
      if (b) walk(k, x + b.x, y + b.y);
    }
  };
  for (const [id, s] of arr.slot) {
    const b = boxes.get(id);
    if (!b) continue;
    const c = s % arr.cols;
    const r = Math.floor(s / arr.cols);
    const o = outer(id, b);
    b.x = (xs[c] ?? 0) + snapDown(((colW[c] ?? 0) - o.width) / 2) + o.m.left;
    b.y = (ys[r] ?? 0) + snapDown(((rowH[r] ?? 0) - o.height) / 2) + o.m.top;
    walk(id, b.x, b.y);
  }
  return { boxes, absolute };
}

/** 格子の形の候補（行 × 列）。升目が足りて、行がまるごと空かない形 */
function shapes(n: number): { rows: number; cols: number }[] {
  const out = new Map<string, { rows: number; cols: number }>();
  for (let rows = 1; rows <= Math.min(n, 4); rows++) {
    for (const cols of [Math.ceil(n / rows), Math.ceil(n / rows) + 1]) {
      if ((rows - 1) * cols >= n) continue;
      out.set(`${rows}x${cols}`, { rows, cols });
    }
  }
  return [...out.values()];
}

/** 試す格子の形。大きい図は縦横の差の小さい形（図が縦や横に長く伸びない形）だけ */
function candidateShapes(roots: number): { rows: number; cols: number }[] {
  const all = shapes(roots);
  if (roots <= LARGE_ROOTS) return all;
  const skew = (s: { rows: number; cols: number }) => Math.abs(s.rows - s.cols);
  return all.sort((a, b) => skew(a) - skew(b)).slice(0, LARGE_SHAPES);
}

/**
 * 並べ方の候補を格子の形ごとに 1 つずつ作る。線でよくつながる枠から順に、いちばん見積もり（estimate）が小さくなる
 * 升目へ置き、そのあと升目の入れ替え・枠の中の並びの入れ替え・枠の中の列の数の変更を、見積もりが下がらなくなるまで
 * 繰り返す（局所探索）。部品の ID・名前・役割は見ない（電源の枠を左に置く、といった決まりも置かない）。
 */
export function arrangements(
  model: DiagramModel,
  tree: Tree,
  sizeOf: (id: string) => Size,
  unlinked: readonly Size[],
): (Arrangement & { estimate: number })[] {
  const ends = wireEnds(model);
  const cards = model.cards
    .filter((c) => tree.parent.has(c.id) && !tree.assemblies.has(c.id))
    .map((c) => c.id);
  const rootOf = new Map<string, string>();
  const mark = (id: string, root: string) => {
    rootOf.set(id, root);
    for (const k of tree.children.get(id) ?? []) mark(k, root);
  };
  for (const r of tree.roots) mark(r, r);
  // 枠どうしの線の本数（置く順を決める）
  const weight = new Map<string, number>();
  const pair = (a: string, b: string) => (a < b ? `${a}|${b}` : `${b}|${a}`);
  for (const { a, b } of ends) {
    const ra = rootOf.get(a);
    const rb = rootOf.get(b);
    if (ra && rb && ra !== rb) weight.set(pair(ra, rb), (weight.get(pair(ra, rb)) ?? 0) + 1);
  }
  const w = (a: string, b: string) => weight.get(pair(a, b)) ?? 0;
  const large = tree.roots.length > LARGE_ROOTS;
  return candidateShapes(tree.roots.length).map((shape) => {
    const arr: Arrangement = {
      ...shape,
      slot: new Map(),
      packing: { order: new Map(tree.children), columns: new Map() },
    };
    const frames = [...tree.children.keys()].filter(
      (id) => (tree.children.get(id)?.length ?? 0) > 1,
    );
    const cost = () => estimate(place(tree, arr, sizeOf), ends, unlinked, frames, cards);
    seed(arr, tree.roots, w, cost, large ? SEED_SLOTS : Number.POSITIVE_INFINITY);
    return {
      ...arr,
      estimate: improve(arr, tree, cost, large ? IMPROVE_EVALS : Number.POSITIVE_INFINITY),
    };
  });
}

/** 空き升目のうち、置いてある升目に近い順に `limit` 個（升目の番号の昇順）。数が `limit` 以下ならすべて */
function nearestFree(arr: Arrangement, limit: number): number[] {
  const used = [...arr.slot.values()];
  const free = Array.from({ length: arr.rows * arr.cols }, (_, s) => s).filter(
    (s) => !used.includes(s),
  );
  if (free.length <= limit) return free;
  const dist = (s: number) =>
    Math.min(
      ...used.map(
        (u) =>
          Math.abs(Math.floor(s / arr.cols) - Math.floor(u / arr.cols)) +
          Math.abs((s % arr.cols) - (u % arr.cols)),
      ),
    );
  return free
    .map((s) => ({ s, d: dist(s) }))
    .sort((a, b) => a.d - b.d || a.s - b.s)
    .slice(0, limit)
    .map((x) => x.s)
    .sort((a, b) => a - b);
}

/**
 * 最初の置き方: 線のいちばん多い枠を中ほどの升目に置き、残りは置いた枠との線の多い順に、見積もりの小さい升目へ。
 * 1 つの枠が試す升目は `slots` 個まで（置いた枠に近い空き升目から）
 */
function seed(
  arr: Arrangement,
  roots: string[],
  w: (a: string, b: string) => number,
  cost: () => number,
  slots: number,
) {
  const total = (id: string) => roots.reduce((s, r) => s + w(id, r), 0);
  const left = [...roots];
  const first = left.reduce((best, r) => (total(r) > total(best) ? r : best), left[0] ?? "");
  arr.slot.set(first, Math.floor((arr.rows - 1) / 2) * arr.cols + Math.floor((arr.cols - 1) / 2));
  left.splice(left.indexOf(first), 1);
  while (left.length > 0) {
    const placed = [...arr.slot.keys()];
    const next = left.reduce((best, r) => {
      const score = (id: string) => placed.reduce((s, p) => s + w(id, p), 0);
      return score(r) > score(best) ? r : best;
    }, left[0] ?? "");
    left.splice(left.indexOf(next), 1);
    let bestSlot = -1;
    let bestCost = Number.POSITIVE_INFINITY;
    for (const s of nearestFree(arr, slots)) {
      arr.slot.set(next, s);
      const c = cost();
      if (c < bestCost) {
        bestCost = c;
        bestSlot = s;
      }
    }
    arr.slot.set(next, bestSlot);
  }
}

/**
 * 枠の中の格子の形として使ってよいか。カードを縦 1 列に積む形（行が列 + 1 より多い）と、横 1 行に長く並べる形
 * （列が行の 2 倍 + 1 より多い）は使わない。交差を減らそうとすると、2 つの中心（配電とデータの中心）の間に
 * 機器を 1 列に積む形が選ばれやすいが、図全体が列に見えるため。
 */
export function compactShape(n: number, cols: number): boolean {
  const rows = Math.ceil(n / cols);
  return rows <= cols + 1 && cols <= 2 * rows + 1;
}

/** 升目の番号 → その升目にあるルート（`slot` の逆引き） */
export function slotIndex(slot: ReadonlyMap<string, number>): Map<number, string> {
  return new Map([...slot].map(([id, s]) => [s, id]));
}

/** 局所探索。見積もりが下がる変更だけを残し、下がらなくなるか、見積もりの回数が `limit` に届いたら終わる。最後の見積もりを返す */
function improve(arr: Arrangement, tree: Tree, cost: () => number, limit: number): number {
  let current = cost();
  let evals = 0;
  const attempt = (apply: () => void, undo: () => void) => {
    if (evals >= limit) return false;
    evals++;
    apply();
    const c = cost();
    if (c < current - 1e-6) {
      current = c;
      return true;
    }
    undo();
    return false;
  };
  for (let round = 0; round < ROUNDS; round++) {
    let changed = false;
    // 升目の入れ替え（空いた升目への移動も含む）
    const n = arr.rows * arr.cols;
    // 升目 → ルート（採用した入れ替えのあとだけ作り直す。毎回全部を走査しない）
    let index = slotIndex(arr.slot);
    for (let i = 0; i < n; i++)
      for (let j = i + 1; j < n; j++) {
        const at = (s: number) => index.get(s);
        const a = at(i);
        const b = at(j);
        if (!a && !b) continue;
        const swap = () => {
          if (a) arr.slot.set(a, j);
          if (b) arr.slot.set(b, i);
        };
        const back = () => {
          if (a) arr.slot.set(a, i);
          if (b) arr.slot.set(b, j);
        };
        if (attempt(swap, back)) {
          changed = true;
          index = slotIndex(arr.slot);
        }
      }
    // 枠の中の並びの入れ替えと、列の数
    for (const [id, kids] of arr.packing.order) {
      for (let i = 0; i < kids.length; i++)
        for (let j = i + 1; j < kids.length; j++) {
          const swap = () => {
            const order = [...(arr.packing.order.get(id) ?? [])];
            [order[i], order[j]] = [order[j] as string, order[i] as string];
            arr.packing.order.set(id, order);
          };
          changed = attempt(swap, swap) || changed;
        }
      const before = arr.packing.columns.get(id) ?? defaultColumns(kids.length);
      for (let c = 1; c <= kids.length; c++) {
        if (c === (arr.packing.columns.get(id) ?? before) || !compactShape(kids.length, c))
          continue;
        const prior = arr.packing.columns.get(id) ?? before;
        changed =
          attempt(
            () => arr.packing.columns.set(id, c),
            () => arr.packing.columns.set(id, prior),
          ) || changed;
      }
    }
    if (!changed || !tree.roots.length) break;
  }
  return current;
}
