import { type DiagramModel, endNames } from "../model";
import {
  type Box,
  CARD_H,
  CARD_W,
  type DiagramLayout,
  GRID,
  type Margin,
  NO_MARGIN,
  type Placement,
  PORT_GAP,
  type Pt,
  type Side,
  type Size,
  snapDown,
  snapUp,
  type Taps,
} from "./geometry";
import { namesSize } from "./labels";

type Card = DiagramModel["cards"][number];

/** カードの端子につながる線の端 1 つと、その線の相手の位置 */
interface End {
  edge: string;
  end: "source" | "target";
  port: string;
  partner: Pt;
  /** 相手の端子（ジャンクションは null） */
  partnerPort: string | null;
  /** この端に書く端子の名前（まとめた線は複数） */
  names: readonly string[];
  /** 相手の端に書く端子の名前 */
  partnerNames: readonly string[];
  /** まとめた線か（どちらかの端に名前が 2 つ以上並ぶ） */
  merged: boolean;
}

/** 線の端ごとの相手の位置（カードの中心。ジャンクションはそこにつながるほかのカードの中心の平均） */
function endsOf(model: DiagramModel, placement: Placement): End[] {
  const center = (id: string): Pt | null => {
    const p = placement.absolute.get(id);
    const b = placement.boxes.get(id);
    return p && b ? { x: p.x + b.width / 2, y: p.y + b.height / 2 } : null;
  };
  const junctionPoints = new Map<string, Pt[]>();
  for (const e of model.edges)
    for (const [j, other] of [
      [e.source.node, e.target.node],
      [e.target.node, e.source.node],
    ] as const) {
      const c = center(other);
      if (!placement.absolute.has(j) && c)
        junctionPoints.set(j, [...(junctionPoints.get(j) ?? []), c]);
    }
  const at = (id: string): Pt | null => {
    const pts = junctionPoints.get(id) ?? [];
    return center(id) ?? (pts.length === 0 ? null : mean(pts));
  };
  return model.edges.flatMap((e) => {
    const source = endNames(e.sourceLabel ?? "");
    const target = endNames(e.targetLabel ?? "");
    const merged = source.length > 1 || target.length > 1;
    return (
      [
        ["source", e.source.port, e.target, source, target],
        ["target", e.target.port, e.source, target, source],
      ] as const
    ).flatMap(([end, port, other, names, partnerNames]) => {
      const partner = port ? at(other.node) : null;
      return port && partner
        ? [{ edge: e.id, end, port, partner, partnerPort: other.port, names, partnerNames, merged }]
        : [];
    });
  });
}

const mean = (pts: Pt[]): Pt => ({
  x: pts.reduce((s, p) => s + p.x, 0) / pts.length,
  y: pts.reduce((s, p) => s + p.y, 0) / pts.length,
});

const NORMAL: Record<Side, Pt> = {
  left: { x: -1, y: 0 },
  right: { x: 1, y: 0 },
  top: { x: 0, y: -1 },
  bottom: { x: 0, y: 1 },
};

const OPPOSITE: Record<Side, Side> = { left: "right", right: "left", top: "bottom", bottom: "top" };

/** 相手 `m` がカード `b`（絶対座標）の外のどちらにいちばん大きく離れているか（横なら左右、縦なら上下） */
function sideToward(b: Box, m: Pt): Side {
  const dx = m.x - (b.x + b.width / 2);
  const dy = m.y - (b.y + b.height / 2);
  return Math.abs(dx) - b.width / 2 >= Math.abs(dy) - b.height / 2
    ? dx >= 0
      ? "right"
      : "left"
    : dy >= 0
      ? "bottom"
      : "top";
}

/** 相手が側 `side` の反対側（カードの中心より裏）にいるか。そこへ線を引くとカードを回り込む */
const behind = (b: Box, side: Side, m: Pt) =>
  (m.x - (b.x + b.width / 2)) * NORMAL[side].x + (m.y - (b.y + b.height / 2)) * NORMAL[side].y < 0;

/** 端子の向きと、分かれ口（タップ）の向き */
export interface PortPlan {
  /** 端子 → 側（線の無いポートは入れない） */
  sides: Map<string, Side>;
  /** 線の ID → その線の端を、端子とは別の側に出すときの側 */
  taps: Map<string, { source?: Side; target?: Side }>;
}

/**
 * 端子の側と分かれ口。端子は、線の相手（の平均）がカードの外のどちらにいちばん大きく離れているかで側を決める。
 * 線の無いポートは並べない（カードの大きさは線のある端子の数だけで決まる。点を出す所は looseSpots）。
 * 何本も線が出る端子（バス）で、相手が端子の側の反対側にいる線は、その相手のいる側に
 * 分かれ口を作ってそこから出す（同じ端子の線なので、端の名前も同じ）。カードを大回りして裏の端子へ戻らないように。
 * `overrides` は線を引いて選び直した側（refine.ts）で、相手の方向より優先する。
 */
export function planPorts(
  model: DiagramModel,
  placement: Placement,
  overrides: ReadonlyMap<string, Side> = new Map(),
): PortPlan {
  const plan: PortPlan = { sides: new Map(), taps: new Map() };
  const ends = endsOf(model, placement);
  for (const card of model.cards) {
    const p = placement.absolute.get(card.id);
    const size = placement.boxes.get(card.id);
    if (!p || !size) continue;
    const b = { ...p, width: size.width, height: size.height };
    for (const port of card.ports) {
      const mine = ends.filter((e) => e.port === port.id);
      if (mine.length === 0) continue;
      const side = overrides.get(port.id) ?? sideToward(b, mean(mine.map((e) => e.partner)));
      plan.sides.set(port.id, side);
      if (mine.length < 2) continue;
      for (const e of mine) {
        if (!behind(b, side, e.partner)) continue;
        const tap = sideToward(b, e.partner);
        if (tap !== side) plan.taps.set(e.edge, { ...plan.taps.get(e.edge), [e.end]: tap });
      }
    }
  }
  return plan;
}

/**
 * 同じ側に並ぶ端子の間隔 [px]。上下の側は端子の名前（線の端のラベル。等幅 9.5px で 1 文字およそ 6px）を線の右に
 * 置くので、いちばん長い名前が隣の線に届かない間隔にする（まとめた線の
 * 名前は 1 行に 1 つずつ書くので、1 つの名前の長さで決まる）。左右の側は名前（高さおよそ 12px）を線の上に置くので、
 * PORT_GAP より 1 格子広く（まとめた線の名前の列には足りないので、roomOf で広げる）。
 */
function gapOf(card: Card, side: Side, plan: PortPlan): number {
  if (side === "left" || side === "right") return PORT_GAP + GRID;
  const longest = Math.max(
    0,
    ...[
      ...card.ports.filter((p) => plan.sides.has(p.id)).map((p) => p.port),
      ...(card.bundled ?? []),
      ...(card.bundledInner ?? []),
    ].map((n) => n.length),
  );
  return Math.max(PORT_GAP, snapUp(longest * 6 + 14));
}

/** 側ごとに並べるもの: 端子か分かれ口と、並べる順を決める線の相手の位置 */
interface Item {
  kind: "port" | "tap";
  id: string;
  end?: "source" | "target";
  order: number;
  partners: Pt[];
  /** この端子（分かれ口）から出る線の端 */
  ends: End[];
  /** この端子（分かれ口）に書く、まとめた線の名前の数（無ければ 0） */
  names: number;
}

/** 名前の列が線の上に伸びるか（左右の側の、まとめた線の端） */
const stacks = (side: Side, item: Item): boolean =>
  item.names > 1 && (side === "left" || side === "right");

/**
 * `side` に並ぶ `item` が、1 つ前（左右の側なら上）の端子から離れる間隔。左右の側では名前の列が線の上に伸びるので、
 * 列の高さの分を空ける。
 */
const roomOf = (card: Card, side: Side, item: Item, plan: PortPlan): number => {
  const gap = gapOf(card, side, plan);
  return stacks(side, item)
    ? Math.max(gap, snapUp(namesSize(Array(item.names).fill("")).height))
    : gap;
};

/** 側に並ぶものが収まる長さ。左右の側に名前の列があれば、先頭の列もカードの高さの中に収める */
function lengthOf(card: Card, side: Side, items: Item[], plan: PortPlan): number {
  const rooms = items.map((it) => roomOf(card, side, it, plan));
  const stacked = items.some((it) => stacks(side, it));
  return rooms.reduce((a, b) => a + b, 0) + (stacked ? GRID : 0);
}

function itemsOf(card: Card, plan: PortPlan, ends: End[]): Map<Side, Item[]> {
  const out = new Map<Side, Item[]>();
  const add = (side: Side, item: Item) => out.set(side, [...(out.get(side) ?? []), item]);
  card.ports.forEach((port, order) => {
    const mine = ends.filter((e) => e.port === port.id);
    const tapOf = (e: End) => plan.taps.get(e.edge)?.[e.end];
    const own = mine.filter((e) => !tapOf(e));
    const portSide = plan.sides.get(port.id);
    if (!portSide) return;
    add(portSide, {
      kind: "port",
      id: port.id,
      order,
      partners: own.map((e) => e.partner),
      ends: own,
      names: Math.max(0, ...own.map((e) => e.names.length)),
    });
    for (const e of mine) {
      const side = tapOf(e);
      if (side)
        add(side, {
          kind: "tap",
          id: e.edge,
          end: e.end,
          order,
          partners: [e.partner],
          ends: [e],
          names: e.names.length,
        });
    }
  });
  return out;
}

/** 端子と分かれ口の数に合わせたカードの大きさ（同じ側に並ぶものが gapOf の間隔で収まる大きさ。最小は CARD_W × CARD_H） */
export function cardSizes(
  model: DiagramModel,
  placement: Placement,
  plan: PortPlan,
): Map<string, Size> {
  const ends = endsOf(model, placement);
  const out = new Map<string, Size>();
  for (const card of model.cards) {
    const items = itemsOf(card, plan, ends);
    const length = (side: Side) => lengthOf(card, side, items.get(side) ?? [], plan);
    out.set(card.id, {
      width: Math.max(CARD_W, length("top"), length("bottom")),
      height: Math.max(CARD_H, length("left"), length("right")),
    });
  }
  return out;
}

/** 名前がカードの間のすき間や枠の余白（pack.ts の GAP の半分と FRAME_PAD）に収まる幅 [px]。上は枠の見出しの分だけ狭い */
const FREE: Margin = { left: 24, right: 24, top: 16, bottom: 24 };
/** 組立品の中のカードの場合（pack.ts の ASSEMBLY_PAD は枠の余白より狭い） */
const ASSEMBLY_FREE: Margin = { left: 16, right: 16, top: 16, bottom: 16 };
/**
 * まとめていない線の名前（1 つだけ）の場合。向かいの名前とは線の高さがずれることが多いので、隣のカードまでのすき間
 * （pack.ts の GAP）をほぼ全部使ってよく、それより長い名前だけ広げる（短い名前のために図を広げない）
 */
const SINGLE_FREE: Margin = { left: 52, right: 52, top: 44, bottom: 44 };

/**
 * カードの周りに足して空ける幅。まとめた線の名前の列は 1 つの名前より大きく、点を描かないポートの名前はここにしか
 * 出ないので、向かい合う列どうし・隣のカード・枠に重ならないだけ離す。上下の側の名前は線の右へ伸びるので、カードの右の縁からはみ出す分も右に空ける。まとめた線の無い
 * カードも、長い名前が隣のカードに届く分は離す。`sizes` はカードの大きさ、`offsets` は選び直した端子の位置（portPositions と同じ）。
 */
export function nameMargins(
  model: DiagramModel,
  placement: Placement,
  plan: PortPlan,
  sizes: ReadonlyMap<string, Size>,
  offsets: ReadonlyMap<string, number> = new Map(),
): Map<string, Margin> {
  const out = new Map<string, Margin>();
  const ends = endsOf(model, placement);
  const parentOf = new Map(model.cards.flatMap((c) => c.ports.map((p) => [p.id, c.parent])));
  const assemblies = new Set(model.cards.filter((c) => c.assembly).map((c) => c.id));
  for (const card of model.cards) {
    const ids = new Set(card.ports.map((p) => p.id));
    const mine = ends.filter((e) => ids.has(e.port));
    if (mine.length === 0) continue;
    const mergedFree = card.parent && assemblies.has(card.parent) ? ASSEMBLY_FREE : FREE;
    const items = itemsOf(card, plan, ends);
    const width = sizes.get(card.id)?.width ?? CARD_W;
    const m = { ...NO_MARGIN };
    for (const e of mine) {
      const free = e.merged ? mergedFree : SINGLE_FREE;
      const widen = (side: Side, need: number) => {
        m[side] = Math.max(m[side], snapUp(Math.max(0, need - free[side])));
      };
      const tap = plan.taps.get(e.edge)?.[e.end];
      const side = tap ?? plan.sides.get(e.port) ?? "left";
      const size = namesSize(e.names);
      if (side === "left" || side === "right") {
        widen(side, size.width);
        // 同じ枠の中で向かい合う端子の名前は、間のすき間を分け合う
        const facing = e.partnerPort ? plan.sides.get(e.partnerPort) : undefined;
        const beside = e.partnerPort !== null && parentOf.get(e.partnerPort) === card.parent;
        if (!e.merged && beside && facing === OPPOSITE[side])
          widen(side, free[side] + (size.width + namesSize(e.partnerNames).width - free[side]) / 2);
        continue;
      }
      widen(side, size.height);
      // 端子からカードの右の縁まで（並びの右端の端子とみなす。選び直した位置があれば、近いほう）
      const count = items.get(side)?.length ?? 1;
      const last = (width - (count - 1) * gapOf(card, side, plan)) / 2;
      const chosen = tap ? undefined : offsets.get(e.port);
      widen("right", size.width - Math.min(last, chosen === undefined ? last : width - chosen));
    }
    if (Object.values(m).some((v) => v > 0)) out.set(card.id, m);
  }
  return out;
}

/** 側に並ぶ端子の、入れ替える組（線を引いて選び直した並び。refine.ts） */
export type Swaps = readonly (readonly [string, string])[];

/** 一列に並んだ相手のうち、遠いほうへの線を外側（カードの中ほどから離れる側）と内側のどちらに置くか */
export type FarSide = "outer" | "inner";

/** 相手が一列に並んでいるとみなす、側に沿った向きのずれ [px]（カードの大きさの半分） */
const sameLine = (side: Side) => (side === "left" || side === "right" ? CARD_H : CARD_W) / 2;

/**
 * 側 `side` に並ぶものの順（左右の側は上から、上下の側は左から）。線の相手の位置の順に並べる。相手がカードから見て
 * 一列に並ぶとき（位置が sameLine より離れていない）は、奥の相手への線は手前の相手を回り込むので、遠い相手ほど外側
 * （カードの中ほどから離れる側）に置く。同じ相手への線どうしは、相手の端子の並びに合わせる（`partnerAlong`。
 * まだ決まっていなければ書いた順で、相手の側があとでこちらに合わせる）。
 */
function orderOnSide(
  b: Box,
  side: Side,
  items: readonly Item[],
  partnerAlong: (e: End) => number | null,
  far: FarSide,
): Item[] {
  const vertical = side === "left" || side === "right";
  const n = NORMAL[side];
  const keyed = items
    .map((it) => {
      const m = it.partners.length > 0 ? mean(it.partners) : null;
      const alongs = it.ends.flatMap((e) => partnerAlong(e) ?? []);
      return {
        it,
        along: m ? (vertical ? m.y : m.x) : 0,
        depth: m ? m.x * n.x + m.y * n.y : 0,
        partner: alongs.length > 0 ? alongs.reduce((s, a) => s + a, 0) / alongs.length : null,
      };
    })
    .toSorted((a, c) => a.along - c.along || a.it.order - c.it.order);
  const lines: (typeof keyed)[] = [];
  for (const k of keyed) {
    const line = lines.at(-1);
    if (line?.[0] && k.along - line[0].along < sameLine(side)) line.push(k);
    else lines.push([k]);
  }
  const middle = vertical ? b.y + b.height / 2 : b.x + b.width / 2;
  return lines.flatMap((line) => {
    const centre = line.reduce((s, k) => s + k.along, 0) / line.length;
    const outward = centre < middle === (far === "outer") ? -1 : 1;
    return line
      .toSorted(
        (a, c) =>
          (a.depth - c.depth) * outward ||
          (a.partner !== null && c.partner !== null ? a.partner - c.partner : 0) ||
          a.it.order - c.it.order,
      )
      .map((k) => k.it);
  });
}

/** `swaps` の組が両方ともこの側にあれば、並びの中で入れ替える */
function swapped(items: Item[], swaps: Swaps): Item[] {
  const out = [...items];
  const indexOf = (id: string) => out.findIndex((it) => it.kind === "port" && it.id === id);
  for (const [p, q] of swaps) {
    const [i, j] = [indexOf(p), indexOf(q)];
    const [a, b] = [out[i], out[j]];
    if (a && b) [out[i], out[j]] = [b, a];
  }
  return out;
}

/**
 * 端子と分かれ口の位置（カードの左上からの相対、端子の中心）。同じ側に並ぶものは、線がカードのすぐ外で
 * 交わらない順（orderOnSide。`swaps` の組は入れ替える）に gapOf の間隔で、側の中ほどに並べる。
 * `offsets` は線を引いて選び直した端子の位置（側の上の位置。refine.ts）で、側からはみ出さず、同じ側のほかの
 * 端子から gapOf 以上離れるときだけ使う（名前が重ならないように）。
 */
export function portPositions(
  model: DiagramModel,
  placement: Placement,
  plan: PortPlan,
  offsets: ReadonlyMap<string, number> = new Map(),
  swaps: Swaps = [],
  far: FarSide = "outer",
): { ports: Map<string, Pt & { side: Side }>; taps: Taps } {
  const ends = endsOf(model, placement);
  const ports = new Map<string, Pt & { side: Side }>();
  const taps: Taps = new Map();
  for (const card of model.cards) {
    const b = placement.boxes.get(card.id);
    const p = placement.absolute.get(card.id);
    if (!b || !p) continue;
    for (const [side, items] of itemsOf(card, plan, ends)) {
      const vertical = side === "left" || side === "right";
      // 先に決めたカードの端子の、この側に沿った位置（同じ相手のカードの中で比べるだけなので、カードの中の相対でよい）
      const partnerAlong = (e: End) => {
        const other =
          taps.get(e.edge)?.[e.end === "source" ? "target" : "source"] ??
          (e.partnerPort ? ports.get(e.partnerPort) : undefined);
        if (!other || (other.side === "left" || other.side === "right") !== vertical) return null;
        return vertical ? other.y : other.x;
      };
      const sorted = swapped(
        orderOnSide({ ...p, width: b.width, height: b.height }, side, items, partnerAlong, far),
        swaps,
      );
      const length = vertical ? b.height : b.width;
      const rooms = sorted.map((it) => roomOf(card, side, it, plan));
      const first = rooms[0] ?? 0;
      const span = rooms.reduce((a, b) => a + b, 0) - first;
      const centred = snapDown((length - span) / 2);
      // 先頭が名前の列なら、列がカードの上の縁から出ない所から始める
      const start = sorted[0] && stacks(side, sorted[0]) ? Math.max(first, centred) : centred;
      let next = start - first;
      const alongs = rooms.map((room) => {
        next += room;
        return next;
      });
      sorted.forEach((it, i) => {
        const wanted = it.kind === "port" ? offsets.get(it.id) : undefined;
        const fits =
          wanted !== undefined &&
          wanted >= GRID &&
          wanted <= length - GRID &&
          (!stacks(side, it) || wanted >= (rooms[i] ?? 0)) &&
          // 離す間隔は、動かしたあとに下（右）になるほうの分（順が入れ替わることがある）
          alongs.every(
            (a, j) => j === i || Math.abs(a - wanted) >= (rooms[a > wanted ? j : i] ?? 0),
          );
        if (fits) alongs[i] = wanted;
      });
      sorted.forEach((it, i) => {
        const along = alongs[i] ?? start;
        const at = {
          x: side === "left" ? 0 : side === "right" ? b.width : along,
          y: side === "top" ? 0 : side === "bottom" ? b.height : along,
          side,
        };
        if (it.kind === "port") ports.set(it.id, at);
        else if (it.end) taps.set(it.id, { ...taps.get(it.id), [it.end]: at });
      });
    }
  }
  return { ports, taps };
}

/**
 * 全部の層の線を入れた表示モデルで、線が 1 本も出ないポート。まとめた線に入っているもの（model.ts の bundled）と、
 * 相手の系を隠したので線が出ないもの（hiddenEnds。端子は restoredPorts が置く）は除く
 */
export function loosePorts(full: DiagramModel): Set<string> {
  const wired = new Set(full.edges.flatMap((e) => [e.source.port, e.target.port]));
  return new Set(
    full.cards.flatMap((c) =>
      c.ports.filter((p) => !wired.has(p.id) && !c.hiddenEnds?.includes(p.port)).map((p) => p.id),
    ),
  );
}

/**
 * 線の無いポート（`loose`）の点を、つなぐドラッグの間だけ出す所。カードの縁の、端子の無い所に散らす（配置は変えない）。
 */
export const looseSpots = (
  model: DiagramModel,
  layout: DiagramLayout,
  loose: ReadonlySet<string>,
): DiagramLayout["ports"] => spotsFor(model, layout, (id) => loose.has(id));

/**
 * 位置の決まっていない端子の位置。位置は全部の層の線で決めるので、まとめた線に入っていて端子を描かないポートには
 * 位置が無い。その層の表示を切ると線も名前も消え、端子だけが残る（`model` はポートに数える）ので、カードの縁の
 * 空いた所に置く（配置は変えない）。`layout` の端子と分かれ口からは離す。もともと線の無いポート（`loose`）は戻さない。
 */
export const restoredPorts = (
  model: DiagramModel,
  layout: DiagramLayout,
  loose: ReadonlySet<string> = new Set(),
): DiagramLayout["ports"] => spotsFor(model, layout, (id) => !loose.has(id));

/** `layout` に位置の無いポートのうち `wanted` のものを、カードの縁の空いた所に置く */
function spotsFor(
  model: DiagramModel,
  layout: DiagramLayout,
  wanted: (id: string) => boolean,
): DiagramLayout["ports"] {
  const out = new Map<string, Pt & { side: Side }>();
  for (const card of model.cards) {
    const box = layout.boxes.get(card.id);
    const missing = card.ports.filter((p) => !layout.ports.has(p.id) && wanted(p.id));
    if (!box || missing.length === 0) continue;
    const taken = [
      ...card.ports.map((p) => layout.ports.get(p.id)),
      ...model.edges.flatMap((e) => {
        const tap = layout.taps.get(e.id);
        return [
          e.source.node === card.id ? tap?.source : undefined,
          e.target.node === card.id ? tap?.target : undefined,
        ];
      }),
    ].filter((p) => p !== undefined);
    for (const port of missing) {
      const at = freeSpot(box, taken);
      taken.push(at);
      out.set(port.id, at);
    }
  }
  return out;
}

/**
 * カードの縁で、`taken` のどれからも離れた所（未接続の端子と同じく、左の側から探す）。間隔は広いほうから試し、空きが
 * 足りなければ詰める（格子でも足りなければ半分ずつ。どの数の端子にも必ず場所がある）
 */
function freeSpot(box: Size, taken: readonly (Pt & { side: Side })[]): Pt & { side: Side } {
  for (let gap = PORT_GAP + GRID; ; gap = gap > GRID ? gap - GRID : gap / 2)
    for (const side of ["left", "right", "bottom", "top"] as const) {
      const vertical = side === "left" || side === "right";
      const length = vertical ? box.height : box.width;
      for (let along = GRID; along <= length - GRID; along += Math.min(gap, GRID)) {
        const free = taken.every(
          (p) => p.side !== side || Math.abs((vertical ? p.y : p.x) - along) >= gap,
        );
        if (free)
          return {
            x: side === "left" ? 0 : side === "right" ? box.width : along,
            y: side === "top" ? 0 : side === "bottom" ? box.height : along,
            side,
          };
      }
    }
}
