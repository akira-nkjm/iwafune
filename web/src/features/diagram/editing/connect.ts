import type { Connection } from "@xyflow/react";
import type { DesignView } from "@/api/types";
import { getT } from "@/i18n";
import { type DiagramModel, ownerOf, portId } from "../model";

/** ドラッグで 2 つのハンドルを繋いだときの意味 */
export type ConnectIntent =
  | { kind: "join"; part: string; port: string; net: string }
  | { kind: "new_net"; a: { part: string; port: string }; b: { part: string; port: string } }
  | { kind: "invalid"; reason: string };

type End = { part: string; port: string; net: string | null } | { junction: string };

/** つなぐ端のネット（分岐点はそのネット。未接続のポートは null） */
const netOf = (end: End) => ("junction" in end ? end.junction : end.net);

function endOf(
  model: DiagramModel,
  node: string,
  handle: string | null | undefined,
  nets: Map<string, string | null>,
): End | null {
  const junction = model.junctions.find((j) => j.id === node);
  if (junction) return { junction: junction.net };
  const card = model.cards.find((c) => c.id === node);
  const part = card ? ownerOf(card) : null;
  if (!card || !part) return null;
  const drawn = card.ports.find((p) => p.id === handle);
  if (drawn?.inner) return null;
  // 点を描かないポート（まとめた線の先頭でないもの）も、ドラッグの間は点を出すので落とせる
  const port = drawn?.port ?? card.bundled?.find((name) => portId(card.id, name) === handle);
  if (port === undefined) return null;
  return { part, port, net: nets.get(`${part}.${port}`) ?? null };
}

/** 端子（`部品.ポート`）→ 接続しているネット（未接続は null）。API の部品の端子の接続先をそのまま引く */
export function portNetsOf(design: DesignView | undefined): Map<string, string | null> {
  const nets = new Map<string, string | null>();
  for (const part of design?.parts ?? [])
    for (const port of part.ports) nets.set(`${part.id}.${port.id}`, port.net);
  return nets;
}

/**
 * 新しいネット `id` を作る間に、ほかのネットに入った端子。確定するとその接続を付け替えてしまうので、無いことを確かめる
 * （`id` に入っているのは、いま作ったネット）
 */
export function takenPort(
  nets: ReadonlyMap<string, string | null>,
  ports: readonly string[],
  id: string,
): { port: string; net: string } | null {
  for (const port of ports) {
    const net = nets.get(port);
    if (net && net !== id) return { port, net };
  }
  return null;
}

/**
 * 繋いだ 2 点から Op を決める: 片方がネット付きか分岐点 → そのネットに参加 / 両方未接続 → 新しいネット /
 * 両方ともネット付き（分岐点を含む） → 断る。まとめたカード（×N）のポートと、たたんだ中の部品の端子は繋げない（どの部品か決まらないため）。
 */
export function connectIntent(
  model: DiagramModel,
  c: Pick<Connection, "source" | "target" | "sourceHandle" | "targetHandle">,
  portNets: Map<string, string | null> = new Map(),
): ConnectIntent {
  const t = getT().diagram.connect;
  const a = endOf(model, c.source, c.sourceHandle, portNets);
  const b = endOf(model, c.target, c.targetHandle, portNets);
  if (!a || !b)
    return {
      kind: "invalid",
      reason: t.merged,
    };
  if ("junction" in a && "junction" in b) return { kind: "invalid", reason: t.junctions };
  if ("part" in a && "part" in b && a.part === b.part)
    return { kind: "invalid", reason: t.samePart };
  const [aNet, bNet] = [netOf(a), netOf(b)];
  // 両方がネットにあれば断る。参加させると、いまのネットから付け替わってしまう
  if (aNet && bNet)
    return { kind: "invalid", reason: aNet === bNet ? t.sameNet : t.otherNets(aNet, bNet) };
  if (aNet && "part" in b) return { kind: "join", part: b.part, port: b.port, net: aNet };
  if (bNet && "part" in a) return { kind: "join", part: a.part, port: a.port, net: bNet };
  if ("junction" in a || "junction" in b) return { kind: "invalid", reason: t.cannot };
  return { kind: "new_net", a: { part: a.part, port: a.port }, b: { part: b.part, port: b.port } };
}
