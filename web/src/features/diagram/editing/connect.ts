import type { Connection } from "@xyflow/react";
import type { DesignView } from "@/api/types";
import { getT } from "@/i18n";
import { type DiagramModel, portId } from "../model";

/** ドラッグで 2 つのハンドルを繋いだときの意味 */
export type ConnectIntent =
  | { kind: "join"; part: string; port: string; net: string }
  | { kind: "new_net"; a: { part: string; port: string }; b: { part: string; port: string } }
  | { kind: "invalid"; reason: string };

type End = { part: string; port: string; net: string | null } | { junction: string };

function endOf(
  model: DiagramModel,
  node: string,
  handle: string | null | undefined,
  nets: Map<string, string | null>,
): End | null {
  const junction = model.junctions.find((j) => j.id === node);
  if (junction) return { junction: junction.net };
  const card = model.cards.find((c) => c.id === node);
  // 点を描かないポート（まとめた線の先頭でないもの）も、ドラッグの間は点を出すので落とせる
  const port =
    card?.ports.find((p) => p.id === handle)?.port ??
    card?.bundled?.find((name) => portId(card.id, name) === handle);
  const part = card?.members[0];
  if (!card || port === undefined || !part || card.members.length > 1 || card.folded) return null;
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
 * 繋いだ 2 点から Op を決める: 分岐点に落とす → そのネットに参加 / 片方がネット付き → そちらに参加 /
 * 両方未接続 → 新しいネット。まとめたカード（×N）のポートは繋げない（どの部品か決まらないため）。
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
  if ("junction" in a && !("junction" in b))
    return { kind: "join", part: b.part, port: b.port, net: a.junction };
  if ("junction" in b && !("junction" in a))
    return { kind: "join", part: a.part, port: a.port, net: b.junction };
  if ("junction" in a || "junction" in b) return { kind: "invalid", reason: t.cannot };
  if (a.part === b.part) return { kind: "invalid", reason: t.samePart };
  if (a.net && b.net)
    return a.net === b.net
      ? { kind: "invalid", reason: t.sameNet }
      : {
          kind: "invalid",
          reason: t.otherNets(a.net, b.net),
        };
  if (a.net) return { kind: "join", part: b.part, port: b.port, net: a.net };
  if (b.net) return { kind: "join", part: a.part, port: a.port, net: b.net };
  return { kind: "new_net", a: { part: a.part, port: a.port }, b: { part: b.part, port: b.port } };
}
