import { describe, expect, it } from "vitest";
import type { DesignView, NetView, PartRow, TreeNode } from "@/api/types";
import { fixture } from "@/test/fixture";
import { buildModel, endNames } from "../model";
import type { Box, DiagramLayout } from "./geometry";
import { endNamesBox, sideOfEnd } from "./labels";
import { layoutModel } from "./layout";

/** 自動配置を丸ごと回すテストの時間の上限（CI の runner は手元より数倍遅いことがある） */
const LAYOUT_TIMEOUT_MS = 30_000;

const box = (l: DiagramLayout, id: string): Box => {
  const p = l.absolute.get(id);
  const b = l.boxes.get(id);
  if (!p || !b) throw new Error(`missing ${id}`);
  return { ...p, width: b.width, height: b.height };
};

describe("まとめた線の端に並ぶ名前", () => {
  type Link = readonly [a: string, b: string, lines: number];
  /** 部品どうしを `lines` 本ずつの電源のネットでつないだ設計。`framed` なら 1 つの枠に入れ、でなければ枠なしで置く */
  const designOf = (links: readonly Link[], framed: boolean): DesignView => {
    const base = fixture.parts.find((p) => p.id === "PCDU") as PartRow;
    const net = fixture.nets.find((n) => n.kind === "power") as NetView;
    const ports = new Map<string, PartRow["ports"]>();
    const nets = links.flatMap(([a, b, lines]) =>
      Array.from({ length: lines }, (_, i): NetView => {
        const id = `${a}_${b}_${i + 1}`;
        const ends = [
          { part: a, port: `${b}_OUT_P${i + 1}` },
          { part: b, port: `${a}_IN_P${i + 1}` },
        ];
        for (const e of ends)
          ports.set(e.part, [
            ...(ports.get(e.part) ?? []),
            { ...(base.ports[0] as PartRow["ports"][number]), id: e.port, net: id },
          ]);
        return { ...net, id, hub: null, master: null, members: ends };
      }),
    );
    const system = framed ? ("power" as const) : null;
    const parent = framed ? "power" : null;
    const parts = [...ports].map(([id, p]): PartRow => ({ ...base, id, system, parent, ports: p }));
    const group = fixture.tree.find((n) => n.id === "power") as TreeNode;
    const leaf = fixture.tree.find((n) => n.id === "PCDU") as TreeNode;
    return {
      ...fixture,
      parts,
      nets,
      tree: [
        ...(framed ? [{ ...group, children: parts.map((p) => p.id) }] : []),
        ...parts.map((p) => ({ ...leaf, id: p.id, label: p.id, system, parent })),
      ],
    };
  };

  const cases: Record<string, readonly Link[]> = {
    "2 枚の間の ×4": [["AA", "BB", 4]],
    "2 枚の間の ×8": [["AA", "BB", 8]],
    "真ん中のカードの両側に ×4": [
      ["AA", "BB", 4],
      ["BB", "CC", 4],
    ],
    "1 枚から 5 枚へ ×2 から ×6": [
      ["AA", "BB", 2],
      ["AA", "CC", 3],
      ["AA", "DD", 4],
      ["AA", "EE", 5],
      ["AA", "FF", 6],
    ],
    "輪につながる 4 枚": [
      ["AA", "BB", 4],
      ["BB", "CC", 3],
      ["CC", "DD", 4],
      ["DD", "AA", 3],
    ],
  };
  for (const [name, links] of Object.entries(cases))
    for (const framed of [true, false])
      it(
        `${name}（${framed ? "枠の中" : "枠なし"}）: どの名前も、ほかの名前とカードに隠れない`,
        async () => {
          const m = buildModel(designOf(links, framed), {
            layers: new Set(["power", "signal"]),
            mergeSiblings: false,
          });
          expect(m.containers.length > 0).toBe(framed);
          expect(m.edges.map((e) => e.label)).toEqual(
            expect.arrayContaining(links.map(([, , n]) => `×${n}`)),
          );
          const l = await layoutModel(m);
          const names = m.edges.flatMap((e) => {
            const pts = l.routes.get(e.id) ?? [];
            return (
              [
                [e.sourceLabel, pts[0], pts[1]],
                [e.targetLabel, pts.at(-1), pts.at(-2)],
              ] as const
            ).map(([label, at, next]) => {
              if (!at || !next) throw new Error(`no route: ${e.id}`);
              const list = endNames(label ?? "");
              return { id: list.join(), box: endNamesBox(at, sideOfEnd(at, next), list) };
            });
          });
          const cards = m.cards.map((c) => ({ id: c.id, box: box(l, c.id) }));
          for (const [i, a] of names.entries())
            for (const b of [...names.slice(i + 1), ...cards]) {
              const [p, q] = [a.box, b.box];
              expect(
                p.x + p.width <= q.x ||
                  q.x + q.width <= p.x ||
                  p.y + p.height <= q.y ||
                  q.y + q.height <= p.y,
                `${a.id} overlaps ${b.id}`,
              ).toBe(true);
            }
        },
        LAYOUT_TIMEOUT_MS,
      );
});
