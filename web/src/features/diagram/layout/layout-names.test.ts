import { describe, expect, it } from "vitest";
import type { DesignView, NetView, PartRow, TreeNode } from "@/api/types";
import { fixture } from "@/test/fixture";
import { buildModel, endNames } from "../model";
import type { Box, DiagramLayout } from "./geometry";
import { endNamesBox, sideOfEnd } from "./labels";
import { layoutModel } from "./layout";
import { cardSizes, planPorts, portPositions } from "./ports";

/** 自動配置を丸ごと回すテストの時間の上限（CI の runner は手元より数倍遅いことがある） */
const LAYOUT_TIMEOUT_MS = 30_000;

const box = (l: DiagramLayout, id: string): Box => {
  const p = l.absolute.get(id);
  const b = l.boxes.get(id);
  if (!p || !b) throw new Error(`missing ${id}`);
  return { ...p, width: b.width, height: b.height };
};

describe("まとめた線の端に並ぶ名前", () => {
  type Link = readonly [a: string, b: string, lines: number, prefix?: string];
  const places = ["枠の中", "組立品の中", "枠なし"] as const;
  /** 部品どうしを `lines` 本ずつの電源のネットでつないだ設計。`where` は部品を置く所（`prefix` は端子の名前の頭） */
  const designOf = (links: readonly Link[], where: (typeof places)[number]): DesignView => {
    const base = fixture.parts.find((p) => p.id === "PCDU") as PartRow;
    const net = fixture.nets.find((n) => n.kind === "power") as NetView;
    const ports = new Map<string, PartRow["ports"]>();
    const nets = links.flatMap(([a, b, lines, prefix = ""]) =>
      Array.from({ length: lines }, (_, i): NetView => {
        const id = `${a}_${b}_${i + 1}`;
        const ends = [
          { part: a, port: `${prefix}${b}_OUT_P${i + 1}` },
          { part: b, port: `${prefix}${a}_IN_P${i + 1}` },
        ];
        for (const e of ends)
          ports.set(e.part, [
            ...(ports.get(e.part) ?? []),
            { ...(base.ports[0] as PartRow["ports"][number]), id: e.port, net: id },
          ]);
        return { ...net, id, hub: null, master: null, members: ends };
      }),
    );
    const system = where === "枠なし" ? null : ("power" as const);
    const parent = { 枠の中: "power", 組立品の中: "BOX", 枠なし: null }[where];
    const inside = [...ports].map(
      ([id, p]): PartRow => ({ ...base, id, system, parent, ports: p }),
    );
    const group = fixture.tree.find((n) => n.id === "power") as TreeNode;
    const leaf = fixture.tree.find((n) => n.id === "PCDU") as TreeNode;
    const children = inside.map((p) => p.id);
    const boxed = where === "組立品の中";
    const parts = boxed
      ? [...inside, { ...base, id: "BOX", system, parent: null, ports: [] }]
      : inside;
    return {
      ...fixture,
      parts,
      nets,
      tree: [
        ...(system ? [{ ...group, children: boxed ? ["BOX"] : children }] : []),
        ...(boxed ? [{ ...leaf, id: "BOX", label: "BOX", parent: "power", children }] : []),
        ...inside.map((p) => ({ ...leaf, id: p.id, label: p.id, system, parent })),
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
    "長い名前の ×2 と ×6": [
      ["AA", "BB", 2, "REGULATED_BUS_OUTPUT_"],
      ["BB", "CC", 6, "REGULATED_BUS_OUTPUT_"],
      ["CC", "DD", 2, "REGULATED_BUS_OUTPUT_"],
    ],
  };
  for (const [name, links] of Object.entries(cases))
    for (const where of places)
      it(
        `${name}（${where}）: どの名前も、ほかの名前とカードに隠れず、外側の箱から出ない`,
        async () => {
          const m = buildModel(designOf(links, where), {
            layers: new Set(["power", "signal"]),
            mergeSiblings: false,
          });
          expect(m.containers.length > 0).toBe(where !== "枠なし");
          expect(m.cards.some((c) => c.assembly)).toBe(where === "組立品の中");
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
          const cards = m.cards
            .filter((c) => !c.assembly)
            .map((c) => ({ id: c.id, box: box(l, c.id) }));
          const parent = m.cards.find((c) => !c.assembly)?.parent;
          if (parent) {
            const outer = box(l, parent);
            for (const { id, box: b } of names)
              expect(
                b.x >= outer.x &&
                  b.y >= outer.y &&
                  b.x + b.width <= outer.x + outer.width &&
                  b.y + b.height <= outer.y + outer.height,
                `${id} leaves ${parent}`,
              ).toBe(true);
          }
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

it("選び直した位置が名前の列の場所に足りなければ使わない（端子の順が入れ替わるときも）", () => {
  const port = (id: string) => ({ id: `card:A::${id}`, port: id });
  const card = (id: string, ports: { id: string; port: string }[]) => ({
    ...{ id, label: id, sub: null, tone: "blue" as const, members: [id], count: 1 },
    ...{ parent: null, ports, assembly: false },
  });
  const edge = (from: string, to: string, names: string) => ({
    ...{ id: from, layer: "power" as const, nets: [from], ends: from, label: null },
    source: { node: "card:A", port: `card:A::${from}` },
    target: { node: `card:${to}`, port: null },
    ...{ sourceLabel: names, targetLabel: null, color: "", dashed: false, detach: null },
  });
  const m = {
    containers: [],
    cards: [
      card("card:A", ["P1", "P2", "P3"].map(port)),
      ...["X", "Y", "Z"].map((id) => card(`card:${id}`, [])),
    ],
    junctions: [],
    edges: [edge("P1", "X", "P1"), edge("P2", "Y", "P2,B,C,D"), edge("P3", "Z", "P3")],
    legend: [],
  };
  const at = { A: [0, 0], X: [600, -40], Y: [600, 30], Z: [600, 100] } as const;
  const placement = {
    absolute: new Map(Object.entries(at).map(([id, [x, y]]) => [`card:${id}`, { x, y }])),
    boxes: new Map(
      Object.entries(at).map(([id, [x, y]]) => [`card:${id}`, { x, y, width: 150, height: 52 }]),
    ),
  };
  const plan = planPorts(m, placement);
  const height = cardSizes(m, placement, plan).get("card:A")?.height ?? 0;
  placement.boxes.set("card:A", { x: 0, y: 0, width: 150, height: height + 24 });
  const y = (offsets?: Map<string, number>) =>
    ["P1", "P2", "P3"].map(
      (p) => portPositions(m, placement, plan, offsets).ports.get(`card:A::${p}`)?.y ?? 0,
    );
  const [, p2 = 0, p3 = 0] = y();
  expect(p2).toBeLessThan(p3);
  // P3 の下 24 px は、名前 1 つなら足りるが、P2 の名前の列（4 行）には足りない
  expect(p3 + 24).toBeLessThanOrEqual(height + 16);
  expect(y(new Map([["card:A::P2", p3 + 24]]))[1]).toBe(p2);
});
