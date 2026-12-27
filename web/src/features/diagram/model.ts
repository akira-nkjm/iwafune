import type { DesignView, NetView, PartRow, Role, System } from "@/api/types";
import { nodeName, systemTree } from "@/lib/design";
import { systemTone } from "@/lib/systems";
import { type Tone, uiVar } from "@/lib/tone";
import { type Layer, layerOf, type PowerCategory, powerCategories, SIGNAL_COLORS } from "./power";
import { visibleCards, visibleModel } from "./visibility";

/**
 * 系統図の表示モデル。設計（部品・製品ツリー・ネット）から、サブシステムの枠・部品のカード・辺を組み立てる。
 * 位置は持たない（layout.ts が決める）。値の計算はせず、つながりを並べ替えるだけ。
 */
export interface DiagramOptions {
  layers: ReadonlySet<Layer>;
  /** 同じカタログ・同じ接続の兄弟の部品を 1 枚の「×N」のカードにまとめる */
  mergeSiblings: boolean;
  /**
   * 枠の名前の言語。系は API の語彙の日英名、入れ子は設計の表示名（無ければ ID）。
   * 2 つの言語を並べると見出しが長くなり、読みにくいので 1 つにする。省くと `"ja"`。
   */
  lang?: "ja" | "en";
  hiddenSystems?: ReadonlySet<System>;
  /** たたんだ入れ子のグループと組立品の ID（`group:`・`card:` の接頭辞は付けない）。1 枚のカードにして出す */
  foldedGroups?: ReadonlySet<string>;
}

export interface DiagramContainer {
  id: string;
  label: string;
  tone: Tone;
  /** 親: 上のグループの枠（`group:`）か、組立品のカード（`card:`）か、なし */
  parent: string | null;
}

export interface DiagramCard {
  id: string;
  label: string;
  role?: Role | null;
  /** 2 行目（カタログ品か種別。どちらも無ければ null） */
  sub: string | null;
  tone: Tone;
  /** カードに含まれる部品（まとめたときは複数） */
  members: string[];
  /** 員数 × まとめた数（1 なら重ねない） */
  count: number;
  /** 親: 組立品のカード（`card:` で始まる）か、サブシステムの枠（`group:`）か、なし */
  parent: string | null;
  /** 端子。`inner` は、たたんだ中の部品につながるネットの端子（`port` はネットの ID。部品のポートではない） */
  ports: { id: string; port: string; inner?: true }[];
  /**
   * 線を 1 本にまとめたので（`aggregate`）、端子を描かないポートの名前。線はまとめた先頭のポートの端子から出て、
   * 名前は線の端に並べて書く。無ければ省く（端子の間隔を決めるとき（layout/ports.ts）と、つなぐドラッグの間だけ
   * 点を出すとき（canvas/port-dots.ts）に読む）
   */
  bundled?: string[];
  /** `bundled` と同じく端子を描かない、たたんだ中の部品のネットの端子（つなげないので、点を出さない） */
  bundledInner?: string[];
  /**
   * 線はあるが、相手のカードを系ごと隠したので出ない端子の ID（名前は、ポートと中の部品のネットで重なることがある）。もともと線の無いポートと違い、端子を残す
   * （layout/ports.ts の loosePorts）。無ければ省く
   */
  hiddenEnds?: string[];
  assembly: boolean;
  /**
   * たたんだグループか組立品（開くための ID と、中の部品の数）。中の部品の線の端子はネットごと。
   * `part` は組立品自身の部品の ID（グループには無い）。組立品自身のポートは、たたんでもそのままの名前で出す
   */
  folded?: { group: string; parts: number; part?: string };
}

export interface DiagramJunction {
  id: string;
  net: string;
  parent: string | null;
}

export interface DiagramEdge {
  id: string;
  layer: Layer;
  nets: string[];
  /** 両端の端子の名前（`PCDU.OUT2>CAM.PWR`。ジャンクションは `(ネット)`）。線を指すキーに使う（routes.ts） */
  ends: string;
  source: { node: string; port: string | null };
  target: { node: string; port: string | null };
  label: string | null;
  sourceLabel: string | null;
  targetLabel: string | null;
  color: string;
  dashed: boolean;
  /** 消したときに切り離すポート（まとめたカードでは null） */
  detach: { part: string; port: string } | null;
}

export interface DiagramModel {
  containers: DiagramContainer[];
  cards: DiagramCard[];
  junctions: DiagramJunction[];
  edges: DiagramEdge[];
  legend: PowerCategory[];
}

/**
 * React Flow のノード ID を作る（web 自身が付ける ID。API の ID ではない）。**接頭辞を知っているのはここだけ**:
 * ノード ID → 保存の ID は `viewIdOf`、ジャンクションのネットは `DiagramJunction.net` から引く（文字列を切らない）
 */
export const groupNodeId = (id: string) => `group:${id}`;
export const cardNodeId = (id: string) => `card:${id}`;
/** 親の部品（組立品）かグループのノード ID */
const containerNodeId = (id: string, parts: { has(id: string): boolean }) =>
  parts.has(id) ? cardNodeId(id) : groupNodeId(id);
/** カード（ノード ID）のポートの ID（React Flow のハンドル ID にもなる） */
export const portId = (card: string, port: string) => `${card}::${port}`;
/** たたんだ中の部品につながるネットの端子の ID。ポートの ID（`card:` で始まる）とは、ポートの名前が何でも重ならない */
const innerId = (card: string, net: string) => `inner:${portId(card, net)}`;
export const junctionNodeId = (net: string) => `junction:${net}`;

/** ノード ID → 図の保存（`view/<view>.toml` の `nodes`）の ID（部品・グループ・ネットの ID そのもの） */
export function viewIdOf(nodeId: string): string {
  for (const make of [cardNodeId, groupNodeId, junctionNodeId]) {
    const prefix = make("");
    if (nodeId.startsWith(prefix)) return nodeId.slice(prefix.length);
  }
  return nodeId;
}

/** カードのポートを持つ部品。どの部品か決まらないカード（同種をまとめたもの・たたんだグループ）は null */
export function ownerOf(card: DiagramCard): string | null {
  if (card.folded) return card.folded.part ?? null;
  return card.members.length === 1 ? (card.members[0] ?? null) : null;
}

function commonPrefix(ids: string[]): string {
  let p = ids[0] ?? "";
  for (const id of ids) while (!id.startsWith(p)) p = p.slice(0, -1);
  return p.replace(/[_-]+$/, "");
}

function signature(p: PartRow): string {
  const ports = p.ports.map((x) => `${x.id}=${x.net ?? ""}`).sort();
  return `${p.catalog ?? ""}|${p.kind ?? ""}|${ports.join(",")}`;
}

interface CardIndex {
  cardOfPart: Map<string, string>;
  cards: DiagramCard[];
}

/** 部品 → カード（組立品は子を中に持つカード、同種の兄弟は 1 枚にまとめる） */
function buildCards(design: DesignView, merge: boolean): CardIndex {
  const tree = new Map(design.tree.map((n) => [n.id, n]));
  const parts = new Map(design.parts.map((p) => [p.id, p]));
  // 子がグループだけの部品も組立品（中に枠が入る）
  const isAssembly = (id: string) => (tree.get(id)?.children.length ?? 0) > 0;
  const parentNode = (p: PartRow): string | null => {
    const parent = tree.get(p.id)?.parent ?? p.parent;
    return parent ? containerNodeId(parent, parts) : null;
  };
  const buckets = new Map<string, PartRow[]>();
  for (const p of design.parts.toSorted((a, b) => a.id.localeCompare(b.id))) {
    const key =
      merge && p.catalog && !isAssembly(p.id)
        ? `${p.system ?? ""}#${p.parent ?? ""}#${signature(p)}`
        : `one#${p.id}`;
    buckets.set(key, [...(buckets.get(key) ?? []), p]);
  }
  const cardOfPart = new Map<string, string>();
  const cards: DiagramCard[] = [];
  for (const group of buckets.values()) {
    const first = group[0];
    if (!first) continue;
    const merged = group.length > 1;
    const id = cardNodeId(first.id);
    for (const p of group) cardOfPart.set(p.id, id);
    const count = group.reduce((n, p) => n + p.count, 0);
    const prefix = merged ? commonPrefix(group.map((p) => p.id)) : first.id;
    cards.push({
      id,
      label: merged ? prefix || (first.kind ?? first.id) : first.id,
      sub: first.catalog ?? first.kind,
      role: first.role,
      tone: systemTone(first.system),
      members: group.map((p) => p.id),
      count,
      parent: parentNode(first),
      ports: first.ports.map((x) => ({ id: portId(id, x.id), port: x.id })),
      assembly: isAssembly(first.id),
    });
  }
  return { cardOfPart, cards };
}

function containersOf(design: DesignView, lang: "ja" | "en"): DiagramContainer[] {
  const parts = new Set(design.parts.map((p) => p.id));
  return design.tree
    .filter((n) => n.node === "group")
    .map((n) => ({
      id: groupNodeId(n.id),
      label: nodeName(n, lang),
      tone: systemTone(n.system),
      parent: n.parent ? containerNodeId(n.parent, parts) : null,
    }));
}

/**
 * カードが 1 枚しか入っていない入れ子の枠を外す。同じ部品をまとめた 1 枚（`RW ×3`）だけを入れた枠は、
 * まとまりを二重に囲むだけなので、カードを親の枠にじかに置く。系の枠（親の無い枠）は残す。
 */
function withoutSingleCardFrames(
  cards: DiagramCard[],
  containers: DiagramContainer[],
  keep: ReadonlySet<string> = new Set(),
): { cards: DiagramCard[]; containers: DiagramContainer[] } {
  const lifted = new Map<string, string | null>();
  for (const c of containers) {
    // たたんだ枠は外さない（外すと、開くボタンのあるカードにならない）
    if (c.parent === null || keep.has(viewIdOf(c.id))) continue;
    const inside = cards.filter((card) => card.parent === c.id);
    const frames = containers.some((x) => x.parent === c.id);
    if (inside.length === 1 && !frames) lifted.set(c.id, c.parent);
  }
  if (lifted.size === 0) return { cards, containers };
  return {
    cards: cards.map((card) =>
      card.parent !== null && lifted.has(card.parent)
        ? { ...card, parent: lifted.get(card.parent) ?? null }
        : card,
    ),
    containers: containers.filter((c) => !lifted.has(c.id)),
  };
}

/** 線の端。`port` は画面に書く名前、`inner` はたたんだ中の部品がつながっている端 */
type End = { card: string; id: string; port: string; part: string; inner: boolean };

/**
 * たたんだグループと組立品を 1 枚のカードに置き換える。その下（入れ子の枠・組立品・まとめたカードも）の部品は
 * すべてそのカードに入り、枠とカードは消える。別のたたんだものの中にあるものは、外側だけ数える。
 * `cardOfPart` は部品 → 新しいカードに付け替える。ポートは線を引くとき（`buildModel`）にネットごとに付ける。
 */
function foldGroups(
  built: { cards: DiagramCard[]; containers: DiagramContainer[] },
  cardOfPart: Map<string, string>,
  folded: ReadonlySet<string>,
): { cards: DiagramCard[]; containers: DiagramContainer[] } {
  const byId = new Map(built.containers.map((c) => [c.id, c]));
  const parents = new Map<string, string | null>([
    ...built.containers.map((c) => [c.id, c.parent] as const),
    ...built.cards.map((c) => [c.id, c.parent] as const),
  ]);
  const roots: (DiagramContainer | DiagramCard)[] = [
    ...built.containers.filter((c) => c.parent !== null && folded.has(viewIdOf(c.id))),
    ...built.cards.filter((c) => c.assembly && folded.has(viewIdOf(c.id))),
  ];
  const rootOf = (id: string): string | null => {
    let found: string | null = null;
    for (let p = parents.get(id) ?? null; p; p = parents.get(p) ?? null) {
      if (roots.some((r) => r.id === p)) found = p;
    }
    return found;
  };
  if (roots.length === 0) return built;
  const inside = new Map<string, DiagramCard[]>();
  for (const card of built.cards) {
    const root = rootOf(card.id);
    if (root) inside.set(root, [...(inside.get(root) ?? []), card]);
  }
  const outer = roots.filter((r) => rootOf(r.id) === null && (inside.get(r.id)?.length ?? 0) > 0);
  const gone = new Set<string>();
  const replacements: DiagramCard[] = [];
  for (const r of outer) {
    const cards = inside.get(r.id) ?? [];
    for (const c of cards) gone.add(c.id);
    const group = viewIdOf(r.id);
    const id = cardNodeId(group);
    const members = cards.flatMap((c) => c.members);
    for (const part of members) cardOfPart.set(part, id);
    if ("assembly" in r) {
      gone.add(r.id);
      replacements.push({
        ...r,
        members: [...r.members, ...members],
        assembly: false,
        folded: { group, parts: members.length, part: group },
      });
      continue;
    }
    replacements.push({
      id,
      label: r.label,
      sub: null,
      tone: r.tone,
      members,
      count: 1,
      parent: r.parent,
      ports: [],
      assembly: false,
      folded: { group, parts: members.length },
    });
  }
  const dropped = (id: string) => gone.has(id) || (byId.has(id) && rootOf(id) !== null);
  return {
    cards: [...built.cards.filter((c) => !gone.has(c.id)), ...replacements],
    containers: built.containers.filter((c) => !dropped(c.id) && !outer.some((r) => r.id === c.id)),
  };
}

/**
 * 星形の中心と線の向き。中心のポートと向き（`collects`）は API の `NetView.hub`（供給元・マスター、無ければ役割から
 * service が決める）。ここはそのポートの端を探すだけ。
 */
function hubOf(
  net: NetView,
  ends: End[],
  cardOfPart: ReadonlyMap<string, string>,
  portId: (card: string, part: string, port: string) => string,
): { hub: End | null; collects: boolean } {
  const port = net.hub?.port;
  const card = port ? cardOfPart.get(port.part) : undefined;
  const hub =
    ends.find((e) => e.card === card && port && e.id === portId(e.card, port.part, port.port)) ??
    null;
  return { hub, collects: hub !== null && (net.hub?.collects ?? false) };
}

/** 線の端（カードのポートかジャンクション）、端に添えるポート名、キーに使う名前（`部品.ポート`） */
type Endpoint = { node: string; port: string | null; label: string | null; name: string };
const endpointOf = (e: End): Endpoint => ({
  node: e.card,
  port: e.id,
  label: e.port,
  name: `${e.part}.${e.port}`,
});

export function buildModel(design: DesignView, opts: DiagramOptions): DiagramModel {
  const grouped = { ...design, tree: systemTree(design) };
  const built = buildCards(grouped, opts.mergeSiblings);
  const { cardOfPart } = built;
  const framed = withoutSingleCardFrames(
    built.cards,
    containersOf(grouped, opts.lang ?? "ja"),
    opts.foldedGroups,
  );
  const { cards, containers } = opts.foldedGroups?.size
    ? foldGroups(framed, cardOfPart, opts.foldedGroups)
    : framed;
  const foldedCards = new Set(cards.filter((c) => c.folded).map((c) => c.id));
  const foldedPorts = new Map<string, Set<string>>();
  const partSystem = new Map(design.parts.map((p) => [p.id, p.system]));
  const categories = powerCategories(design);
  const cardById = new Map(cards.map((c) => [c.id, c]));
  const junctions: DiagramJunction[] = [];
  const raw: DiagramEdge[] = [];
  const usedPorts = new Set<string>();
  // 系を隠さなければ線の出るポート（下で隠した系の端を落とす前に集める。たたんでも、たたまなくても同じになるように）
  const wiredPorts = new Set<string>();

  for (const net of design.nets.toSorted((a, b) => a.id.localeCompare(b.id))) {
    const layer = layerOf(net);
    if (!opts.layers.has(layer)) continue;
    // 端子: 部品のポート。たたんだカードの中の部品はネットごとに 1 つにまとめ、組立品自身のポートが同じネットに
    // あればそのポートに合わせる（同じ所へ行く端子を 2 つ出さない）
    const terminal = (card: string, part: string, port: string): Omit<End, "card"> => {
      const own = (name: string) => ({ id: portId(card, name), port: name });
      if (!foldedCards.has(card)) return { ...own(port), part, inner: false };
      const owner = cardById.get(card)?.folded?.part;
      if (part === owner) return { ...own(port), part, inner: false };
      const system = owner ? partSystem.get(owner) : undefined;
      const shared =
        owner && !(system && opts.hiddenSystems?.has(system))
          ? net.members.find((m) => m.part === owner && m.port)?.port
          : undefined;
      if (owner && shared) return { ...own(shared), part: owner, inner: true };
      return { id: innerId(card, net.id), port: net.id, part, inner: true };
    };
    const wired = new Set(
      net.members.flatMap(({ part, port }) => {
        const card = part ? cardOfPart.get(part) : undefined;
        return card && port ? [terminal(card, part ?? "", port).id] : [];
      }),
    );
    if (wired.size > 1) for (const id of wired) wiredPorts.add(id);
    // 隠した系の部品が中心（ハブ）の線は、たたんだカードの中にあっても丸ごと出さない
    // （隠れたハブを残りの端どうしの線に置き換えない。たたまなければカードごと消えるのと同じ）
    const hubPart = net.hub?.port.part;
    const hubCard = hubPart ? cardOfPart.get(hubPart) : undefined;
    const hubSystem = hubPart ? partSystem.get(hubPart) : undefined;
    if (hubCard && foldedCards.has(hubCard) && hubSystem && opts.hiddenSystems?.has(hubSystem))
      continue;
    const seen = new Map<string, End>();
    for (const m of net.members) {
      const { part } = m;
      const card = part ? cardOfPart.get(part) : undefined;
      if (!part || !m.port || !card) continue;
      // たたむ前と同じく、隠した系の部品につながる線は出さない（同じカードに見える部品があっても）
      const system = partSystem.get(part);
      if (foldedCards.has(card) && system && opts.hiddenSystems?.has(system)) continue;
      const end = { card, ...terminal(card, part, m.port) };
      const known = seen.get(end.id);
      if (known) known.inner ||= end.inner;
      else seen.set(end.id, end);
      if (end.inner && end.part !== cardById.get(card)?.folded?.part)
        foldedPorts.set(card, (foldedPorts.get(card) ?? new Set()).add(net.id));
    }
    const ends = [...seen.values()];
    if (ends.length < 2) continue;
    const cat = categories.get(net.id);
    const color =
      layer === "signal"
        ? net.kind === "rf"
          ? SIGNAL_COLORS.rf
          : SIGNAL_COLORS.data
        : (cat?.color ?? uiVar.ink3);
    const mergedEnd = (e: End) => {
      const card = cardById.get(e.card);
      return card !== undefined && ownerOf(card) === null;
    };
    // member: 中心でない側の端（線を消すとこのポートを切り離す）。other: 中心の端（ジャンクションなら null）
    const edge = (
      from: Endpoint,
      to: Endpoint,
      member: End,
      other: End | null,
      i: number,
    ): DiagramEdge => ({
      id: `${net.id}#${i}`,
      layer,
      nets: [net.id],
      ends: `${from.name}>${to.name}`,
      source: { node: from.node, port: from.port },
      target: { node: to.node, port: to.port },
      label: layer === "signal" ? (net.protocol ?? net.id) : null,
      sourceLabel: from.label,
      targetLabel: to.label,
      color,
      dashed: net.kind === "rf",
      // たたんだ中の部品につながる線は、外側の端も切り離せない（たたんだ中のつながりは編集しない）。同じネットの
      // ほかの線は切り離せる
      detach:
        mergedEnd(member) || member.inner || other?.inner
          ? null
          : { part: member.part, port: member.port },
    });
    const { hub, collects } = hubOf(
      net,
      ends,
      cardOfPart,
      (card, part, port) => terminal(card, part, port).id,
    );
    if (hub || ends.length === 2) {
      const h = hub ?? (ends[0] as End);
      ends
        .filter((e) => e !== h)
        .forEach((e, i) => {
          const [from, to] = collects ? [e, h] : [h, e];
          raw.push(edge(endpointOf(from), endpointOf(to), e, h, i));
        });
    } else {
      const j = junctionNodeId(net.id);
      const parents = new Set(ends.map((e) => cardById.get(e.card)?.parent ?? null));
      junctions.push({
        id: j,
        net: net.id,
        parent: parents.size === 1 ? ([...parents][0] ?? null) : null,
      });
      ends.forEach((e, i) => {
        raw.push(
          edge(
            { node: j, port: null, label: null, name: `(${net.id})` },
            endpointOf(e),
            e,
            null,
            i,
          ),
        );
      });
    }
  }

  const edges = aggregate(raw);
  for (const e of raw) for (const { port } of [e.source, e.target]) if (port) usedPorts.add(port);
  const heads = new Set(edges.flatMap((e) => [e.source.port, e.target.port]));
  // 相手のカードを系ごと隠した線は、線も端の名前も出ない。まとめた線に入っていても、端子は残す
  const shown = opts.hiddenSystems
    ? new Set(visibleCards(cards, design, opts.hiddenSystems).map((c) => c.id))
    : null;
  const drawn = (id: string) => !shown || !cardById.has(id) || shown.has(id);
  // 線はあるのに、まとめた線の先頭でないので端が出ないポート。端子を残すと未接続に見えるので描かない
  const bundledPorts = new Set(
    raw
      .filter((e) => drawn(e.source.node) && drawn(e.target.node))
      .flatMap((e) => [e.source.port, e.target.port])
      .filter((p): p is string => p !== null && !heads.has(p)),
  );
  const legend = [
    ...new Map(
      [...categories.entries()]
        .filter(([n]) => {
          const net = design.nets.find((x) => x.id === n);
          return net ? opts.layers.has(layerOf(net)) : false;
        })
        .map(([, c]) => [c.key, c]),
    ).values(),
  ].sort((a, b) => a.order - b.order);

  const model: DiagramModel = {
    containers,
    cards: cards.map((c) => {
      const inner = [...(foldedPorts.get(c.id) ?? [])]
        .sort()
        .map((net) => ({ id: innerId(c.id, net), port: net, inner: true as const }));
      // 隠した系の組立品は、たたむ前はカードごと消えるので、自身のポートは出さない
      const system = c.folded?.part ? partSystem.get(c.folded.part) : undefined;
      const own = system && opts.hiddenSystems?.has(system) ? [] : c.ports;
      const all: DiagramCard["ports"] = [...own, ...inner];
      const namesOf = (inner: boolean) =>
        all.filter((p) => bundledPorts.has(p.id) && !!p.inner === inner).map((p) => p.port);
      const [bundled, bundledInner] = [namesOf(false), namesOf(true)];
      return {
        ...c,
        // 単一部品のカードは未接続のポートも残す（そこから新しいネットを作れるように）。まとめたカードは接続済みだけ
        ports: all.filter(
          (p) =>
            !bundledPorts.has(p.id) &&
            (usedPorts.has(p.id) || p.port === "" || (ownerOf(c) !== null && !p.inner)),
        ),
        ...(bundled.length > 0 ? { bundled } : {}),
        ...(bundledInner.length > 0 ? { bundledInner } : {}),
      };
    }),
    junctions,
    edges,
    legend,
  };
  const visible = opts.hiddenSystems
    ? withHiddenEnds(visibleModel(model, design, opts.hiddenSystems), wiredPorts)
    : model;
  // 名前をそろえるのは、出す線が決まってから（隠した線の名前を、残る線に書かない）
  return { ...visible, edges: shareNames(visible.edges) };
}

/** 系を隠さなければ線の出るポート（`wired`）のうち、系を隠した図に線が残らないものを、カードに書き添える */
function withHiddenEnds(model: DiagramModel, wired: ReadonlySet<string>): DiagramModel {
  const ends = new Set(model.edges.flatMap((e) => [e.source.port, e.target.port]));
  const cards = model.cards.map((c) => {
    const hiddenEnds = c.ports.filter((p) => wired.has(p.id) && !ends.has(p.id)).map((p) => p.id);
    return hiddenEnds.length > 0 ? { ...c, hiddenEnds } : c;
  });
  return { ...model, cards };
}

/** まとめた線の端に並べる端子の名前の区切り。手で書いた設計の名前は「,」を含むことがあるので、使わない */
const NAME_SEPARATOR = "\n";

/** 線の端の名前を、端子 1 つずつに分ける（まとめた線は複数。1 行に 1 つずつ書く） */
export const endNames = (label: string): string[] => label.split(NAME_SEPARATOR);

/**
 * 同じ端子から出る線の端の名前をそろえる。名前は端子の脇の同じ場所に書くので、まとめた線の名前の列に、同じ端子の
 * ほかの線の短い列が重なって隠さないように、どの線にも全部の名前を付ける。
 */
function shareNames(edges: DiagramEdge[]): DiagramEdge[] {
  const names = new Map<string, Set<string>>();
  const ends = edges.flatMap((e) => [
    { port: e.source.port, label: e.sourceLabel },
    { port: e.target.port, label: e.targetLabel },
  ]);
  for (const { port, label } of ends)
    if (port && label) names.set(port, new Set([...(names.get(port) ?? []), ...endNames(label)]));
  const all = (port: string | null, label: string | null) =>
    port && label ? [...(names.get(port) ?? [])].join(NAME_SEPARATOR) : label;
  return edges.map((e) => ({
    ...e,
    sourceLabel: all(e.source.port, e.sourceLabel),
    targetLabel: all(e.target.port, e.targetLabel),
  }));
}

/** 同じ 2 枚のカードの間の、同じプロトコル（電源は同じ系統）の辺を 1 本にまとめて「×N」にする */
function aggregate(raw: DiagramEdge[]): DiagramEdge[] {
  const by = new Map<string, DiagramEdge[]>();
  for (const e of raw) {
    const key = `${e.source.node}|${e.target.node}|${e.layer}|${e.layer === "signal" ? e.label : e.color}`;
    by.set(key, [...(by.get(key) ?? []), e]);
  }
  return [...by.values()].map((list) => {
    const first = list[0] as DiagramEdge;
    if (list.length === 1) return first;
    const uniq = (xs: (string | null)[]) =>
      [...new Set(xs.filter((x): x is string => !!x))].join(NAME_SEPARATOR);
    return {
      ...first,
      id: list.map((e) => e.id).join("+"),
      nets: [...new Set(list.flatMap((e) => e.nets))],
      label: first.layer === "signal" ? `${first.label ?? ""}×${list.length}` : `×${list.length}`,
      sourceLabel: uniq(list.map((e) => e.sourceLabel)),
      targetLabel: uniq(list.map((e) => e.targetLabel)),
      detach: null,
    };
  });
}
