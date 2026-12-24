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

/** カードの端子につながる線の端 1 つと、その線の相手の位置 */
interface End {
  edge: string;
  end: "source" | "target";
  port: string;
  partner: Pt;
  /** まとめた線の、この端に書く端子の名前（まとめていない線は空） */
  names: readonly string[];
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
        ["source", e.source.port, e.target.node, source],
        ["target", e.target.port, e.source.node, target],
      ] as const
    ).flatMap(([end, port, other, names]) => {
      const partner = port ? at(other) : null;
      return port && partner
        ? [{ edge: e.id, end, port, partner, names: merged ? names : [] }]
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
  /** 端子 → 側 */
  sides: Map<string, Side>;
  /** 線の ID → その線の端を、端子とは別の側に出すときの側 */
  taps: Map<string, { source?: Side; target?: Side }>;
}

/**
 * 端子の側と分かれ口。端子は、線の相手（の平均）がカードの外のどちらにいちばん大きく離れているかで側を決める
 * （線の無い端子は左）。何本も線が出る端子（バス）で、相手が端子の側の反対側にいる線は、その相手のいる側に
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
      if (mine.length === 0) {
        plan.sides.set(port.id, "left");
        continue;
      }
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
function gapOf(card: DiagramModel["cards"][number], side: Side): number {
  if (side === "left" || side === "right") return PORT_GAP + GRID;
  const longest = Math.max(
    0,
    ...[...card.ports.map((p) => p.port), ...(card.bundled ?? [])].map((n) => n.length),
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
const roomOf = (card: DiagramModel["cards"][number], side: Side, item: Item): number => {
  const gap = gapOf(card, side);
  return stacks(side, item)
    ? Math.max(gap, snapUp(namesSize(Array(item.names).fill("")).height))
    : gap;
};

/** 側に並ぶものが収まる長さ。左右の側に名前の列があれば、先頭の列もカードの高さの中に収める */
function lengthOf(card: DiagramModel["cards"][number], side: Side, items: Item[]): number {
  const rooms = items.map((it) => roomOf(card, side, it));
  const stacked = items.some((it) => stacks(side, it));
  return rooms.reduce((a, b) => a + b, 0) + (stacked ? GRID : 0);
}

function itemsOf(
  card: DiagramModel["cards"][number],
  plan: PortPlan,
  ends: End[],
): Map<Side, Item[]> {
  const out = new Map<Side, Item[]>();
  const add = (side: Side, item: Item) => out.set(side, [...(out.get(side) ?? []), item]);
  card.ports.forEach((port, order) => {
    const mine = ends.filter((e) => e.port === port.id);
    const tapOf = (e: End) => plan.taps.get(e.edge)?.[e.end];
    add(plan.sides.get(port.id) ?? "left", {
      kind: "port",
      id: port.id,
      order,
      partners: mine.filter((e) => !tapOf(e)).map((e) => e.partner),
      names: Math.max(0, ...mine.filter((e) => !tapOf(e)).map((e) => e.names.length)),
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
    const length = (side: Side) => lengthOf(card, side, items.get(side) ?? []);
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
 * カードの周りに足して空ける幅。まとめた線の名前の列は 1 つの名前より大きく、点を描かないポートの名前はここにしか
 * 出ないので、向かい合う列どうし・隣のカード・枠に重ならないだけ離す。上下の側の名前は線の右へ伸びるので、カードの右の縁からはみ出す分も右に空ける。まとめた線の無い
 * カードは入れない。`sizes` はカードの大きさ、`offsets` は選び直した端子の位置（portPositions と同じ）。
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
  const assemblies = new Set(model.cards.filter((c) => c.assembly).map((c) => c.id));
  for (const card of model.cards) {
    const ids = new Set(card.ports.map((p) => p.id));
    const mine = ends.filter((e) => e.names.length > 0 && ids.has(e.port));
    if (mine.length === 0) continue;
    const free = card.parent && assemblies.has(card.parent) ? ASSEMBLY_FREE : FREE;
    const items = itemsOf(card, plan, ends);
    const width = sizes.get(card.id)?.width ?? CARD_W;
    const m = { ...NO_MARGIN };
    const widen = (side: Side, need: number) => {
      m[side] = Math.max(m[side], snapUp(Math.max(0, need - free[side])));
    };
    for (const e of mine) {
      const tap = plan.taps.get(e.edge)?.[e.end];
      const side = tap ?? plan.sides.get(e.port) ?? "left";
      const size = namesSize(e.names);
      if (side === "left" || side === "right") {
        widen(side, size.width);
        continue;
      }
      widen(side, size.height);
      // 端子からカードの右の縁まで（並びの右端の端子とみなす。選び直した位置があれば、近いほう）
      const count = items.get(side)?.length ?? 1;
      const last = (width - (count - 1) * gapOf(card, side)) / 2;
      const chosen = tap ? undefined : offsets.get(e.port);
      widen("right", size.width - Math.min(last, chosen === undefined ? last : width - chosen));
    }
    out.set(card.id, m);
  }
  return out;
}

/**
 * 端子と分かれ口の位置（カードの左上からの相対、端子の中心）。同じ側に並ぶものは、線の相手の位置の順（左右の側は
 * 上から、上下の側は左から）に gapOf の間隔で、側の中ほどに並べる。線がカードのすぐ外で交わらないようにするため。
 * `offsets` は線を引いて選び直した端子の位置（側の上の位置。refine.ts）で、側からはみ出さず、同じ側のほかの
 * 端子から gapOf 以上離れるときだけ使う（名前が重ならないように）。
 */
export function portPositions(
  model: DiagramModel,
  placement: Placement,
  plan: PortPlan,
  offsets: ReadonlyMap<string, number> = new Map(),
): { ports: Map<string, Pt & { side: Side }>; taps: Taps } {
  const ends = endsOf(model, placement);
  const ports = new Map<string, Pt & { side: Side }>();
  const taps: Taps = new Map();
  for (const card of model.cards) {
    const b = placement.boxes.get(card.id);
    if (!b) continue;
    for (const [side, items] of itemsOf(card, plan, ends)) {
      const vertical = side === "left" || side === "right";
      const key = (it: Item) =>
        it.partners.length > 0 ? (vertical ? mean(it.partners).y : mean(it.partners).x) : 0;
      const sorted = items.toSorted((a, c) => key(a) - key(c) || a.order - c.order);
      const length = vertical ? b.height : b.width;
      const rooms = sorted.map((it) => roomOf(card, side, it));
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
 * 位置の決まっていない端子の位置。位置は全部の層の線で決めるので、まとめた線に入っていて端子を描かないポートには
 * 位置が無い。その層の表示を切ると線も名前も消え、端子だけが残る（`model` はポートに数える）ので、カードの縁の
 * 空いた所に置く（配置は変えない）。`layout` の端子と分かれ口からは離す。
 */
export function restoredPorts(model: DiagramModel, layout: DiagramLayout): DiagramLayout["ports"] {
  const out = new Map<string, Pt & { side: Side }>();
  for (const card of model.cards) {
    const box = layout.boxes.get(card.id);
    const missing = card.ports.filter((p) => !layout.ports.has(p.id));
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
