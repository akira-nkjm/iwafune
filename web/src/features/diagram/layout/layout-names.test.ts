import { describe, expect, it } from "vitest";
import type { DesignView, NetView, PartRow, System, TreeNode } from "@/api/types";
import { fixture } from "@/test/fixture";
import { sensorsDesign, wheelsDesign } from "@/test/linked-design";
import { buildModel, type DiagramModel, endNames } from "../model";
import type { Layer } from "../power";
import type { Box, DiagramLayout, Pt } from "./geometry";
import { endNameBoxes, endNamesBox, labelBox, overlaps, sideOfEnd } from "./labels";
import { drawLayout, layoutModel, planLayout } from "./layout";
import { cardSizes, planPorts, portPositions, restoredPorts } from "./ports";
import { lineStats } from "./score";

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

  it(
    "層の表示を切ると、まとめていたポートの端子をカードの縁の空いた所に戻す（配置は変えない）",
    async () => {
      for (const lines of [2, 8]) {
        const design = designOf([["AA", "BB", lines]], "枠の中");
        const of = (layer: Layer[]) =>
          buildModel(design, { layers: new Set(layer), mergeSiblings: false });
        const full = of(["power", "signal"]);
        const shown = of(["signal"]);
        expect(full.cards.map((c) => c.bundled?.length)).toEqual([lines - 1, lines - 1]);
        const plan = planLayout(full);
        const before = drawLayout(plan, full);
        const after = drawLayout(plan, shown);
        expect(after.boxes).toEqual(before.boxes);
        for (const c of shown.cards) {
          expect(c.ports).toHaveLength(lines);
          const b = after.boxes.get(c.id) as Box;
          const spots = c.ports.map((p) => {
            const at = after.ports.get(p.id);
            if (!at) throw new Error(`no position: ${p.id}`);
            expect(at.x === 0 || at.x === b.width || at.y === 0 || at.y === b.height).toBe(true);
            expect(at.x >= 0 && at.x <= b.width && at.y >= 0 && at.y <= b.height).toBe(true);
            return `${at.x},${at.y}`;
          });
          expect(new Set(spots).size).toBe(lines);
        }
      }
    },
    LAYOUT_TIMEOUT_MS,
  );
});

describe("制御器 1 台に、グループの中の部品を何本もの線でつないだ図", () => {
  const cases: [name: string, design: DesignView, folded: string[], crossings: number][] = [
    ["ホイール 4 台のグループを開いた図", wheelsDesign(), [], 0],
    ["ホイール 4 台のグループをたたんだ図", wheelsDesign(), ["RW"], 0],
    ["センサ 4 個（2 段）", sensorsDesign(4), [], 0],
    // 書いた順に端子を並べていたときは、交差が 2 つ残っていた（#819）
    ["センサ 6 個（2 段）", sensorsDesign(6), [], 0],
    // 同じく 9
    ["センサ 10 個（3 段）", sensorsDesign(10), [], 4],
  ];
  it.each(cases)(
    "%s: 線のラベルと名前は、どの名前・カードにも重ならず、交差は少ない",
    async (_, design, folded, crossings) => {
      const m = buildModel(design, {
        layers: new Set(["power", "signal"]),
        mergeSiblings: false,
        foldedGroups: new Set(folded),
      });
      const l = await layoutModel(m);
      const names = endNameBoxes(m.edges, l.routes);
      const cards = m.cards.map((c) => box(l, c.id));
      const labels = [...l.labels].map(([id, at]) =>
        labelBox(at, m.edges.find((e) => e.id === id)?.label ?? ""),
      );
      expect(names.length).toBeGreaterThan(0);
      expect(labels.length).toBeGreaterThan(0);
      for (const b of labels) expect([...names, ...cards].some((x) => overlaps(b, x))).toBe(false);
      for (const [i, b] of names.entries())
        expect([...names.slice(i + 1), ...cards].some((x) => overlaps(b, x))).toBe(false);
      const stats = lineStats(m, l);
      expect(stats.crossings).toBeLessThanOrEqual(crossings);
      expect(stats.overlaps).toBe(0);
    },
    LAYOUT_TIMEOUT_MS,
  );
});

it(
  "線の無いポートが多くても、カードの大きさ・配置・経路は変わらず、点を出す所はカードの縁に 1 つずつある",
  async () => {
    const design = sensorsDesign(4);
    const spare = Array.from({ length: 30 }, (_, i) => `A_LONG_SPARE_PORT_NAME_${i}`);
    const crowded: DesignView = {
      ...design,
      parts: design.parts.map((p) =>
        p.id === "AOBC"
          ? {
              ...p,
              ports: [
                ...p.ports,
                ...spare.map((id) => ({
                  ...(p.ports[0] as (typeof p.ports)[number]),
                  id,
                  net: null,
                })),
              ],
            }
          : p,
      ),
    };
    const of = (d: DesignView) =>
      buildModel(d, { layers: new Set(["power", "signal"]), mergeSiblings: false });
    const [plain, l] = await Promise.all([layoutModel(of(design)), layoutModel(of(crowded))]);
    expect(l.boxes).toEqual(plain.boxes);
    expect(l.ports).toEqual(plain.ports);
    expect(l.routes).toEqual(plain.routes);
    expect([...(l.loose ?? [])].map(([id]) => id)).toEqual(spare.map((p) => `card:AOBC::${p}`));
    const b = box(l, "card:AOBC");
    const spots = [...(l.loose ?? new Map<string, Pt>()).values()].map((p) => {
      expect(p.x === 0 || p.x === b.width || p.y === 0 || p.y === b.height).toBe(true);
      return `${p.x},${p.y}`;
    });
    expect(new Set(spots).size).toBe(spare.length);
  },
  LAYOUT_TIMEOUT_MS,
);

it(
  "相手の系を隠して線が出ないポートは、線の無いポートに数えず、端子を残す",
  async () => {
    const design: DesignView = {
      ...fixture,
      parts: fixture.parts.map((p) =>
        p.id === "PCDU" ? { ...p, ports: [...p.ports, { id: "SPARE", net: null }] } : p,
      ),
    };
    const of = (hidden: System[]) =>
      buildModel(design, {
        layers: new Set(["power", "signal", "gnd"]),
        mergeSiblings: false,
        hiddenSystems: new Set(hidden),
      });
    const pcdu = (m: DiagramModel) => m.cards.find((c) => c.members[0] === "PCDU");
    const hidden = of(["aocs", "comm"]);
    expect(pcdu(of([]))?.hiddenEnds).toBeUndefined();
    const ends = pcdu(hidden)?.hiddenEnds ?? [];
    expect(ends.length).toBeGreaterThan(0);
    expect(ends).not.toContain("SPARE");
    const l = await layoutModel(hidden);
    for (const port of ends) expect(l.ports.has(`card:PCDU::${port}`), port).toBe(true);
    const loose = [...(l.loose?.keys() ?? [])];
    expect(loose).toContain("card:PCDU::SPARE");
    for (const port of ends) expect(loose).not.toContain(`card:PCDU::${port}`);
  },
  LAYOUT_TIMEOUT_MS,
);

it("名前の箱は、渡した線すべての、名前のある端の分だけ（同じ端子から出る線の同じ箱は 1 つ）", () => {
  const routes = new Map([
    [
      "a",
      [
        { x: 0, y: 100 },
        { x: 80, y: 100 },
      ],
    ],
    [
      "b",
      [
        { x: 0, y: 200 },
        { x: 80, y: 200 },
      ],
    ],
  ]);
  const boxes = endNameBoxes(
    [
      { id: "a", sourceLabel: "P1", targetLabel: "Q1\nQ2" },
      { id: "b", sourceLabel: "R1\nR2\nR3", targetLabel: null },
      { id: "b", sourceLabel: "R1\nR2\nR3", targetLabel: null },
      { id: "no-route", sourceLabel: "S1\nS2", targetLabel: null },
    ],
    routes,
  );
  expect(boxes).toEqual([
    endNamesBox({ x: 0, y: 100 }, "right", ["P1"]),
    endNamesBox({ x: 80, y: 100 }, "left", ["Q1", "Q2"]),
    endNamesBox({ x: 0, y: 200 }, "right", ["R1", "R2", "R3"]),
  ]);
});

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

it("選び直した位置が名前の列の場所に足りなければ使わない（端子の順が入れ替わるときも）", () => {
  const m = {
    containers: [],
    cards: [
      card("card:A", ["P1", "P2", "P3"].map(port)),
      ...["X", "Y", "Z"].map((id) => card(`card:${id}`, [])),
    ],
    junctions: [],
    edges: [edge("P1", "X", "P1"), edge("P2", "Y", "P2\nB\nC\nD"), edge("P3", "Z", "P3")],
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

it("縦一列の相手には、遠いものほど外側（か内側）の端子から出し、`swaps` の組は入れ替える", () => {
  const m = {
    containers: [],
    cards: [
      card("card:A", ["P1", "P2", "P3", "P4"].map(port)),
      ...["X", "Y", "Z", "W"].map((id) => card(`card:${id}`, [])),
    ],
    junctions: [],
    // 書いた順は近い・遠い・近い・遠い。左の列が X（近い）と Y、右の列が Z（近い）と W
    edges: [
      edge("P1", "X", "P1"),
      edge("P2", "Y", "P2"),
      edge("P3", "Z", "P3"),
      edge("P4", "W", "P4"),
    ],
    legend: [],
  };
  const at = { A: [100, 0], X: [0, 200], Y: [0, 400], Z: [300, 200], W: [300, 400] } as const;
  const placement = {
    absolute: new Map(Object.entries(at).map(([id, [x, y]]) => [`card:${id}`, { x, y }])),
    boxes: new Map(
      Object.entries(at).map(([id, [x, y]]) => [
        `card:${id}`,
        { x, y, width: id === "A" ? 240 : 150, height: 52 },
      ]),
    ),
  };
  const plan = planPorts(m, placement);
  const order = (swaps: [string, string][], far: "outer" | "inner") =>
    [...portPositions(m, placement, plan, new Map(), swaps, far).ports]
      .filter(([, p]) => p.side === "bottom")
      .toSorted(([, p], [, q]) => p.x - q.x)
      .map(([id]) => id);
  const ids = (...ports: string[]) => ports.map((p) => `card:A::${p}`);
  expect(order([], "outer")).toEqual(ids("P2", "P1", "P3", "P4"));
  expect(order([], "inner")).toEqual(ids("P1", "P2", "P4", "P3"));
  expect(order([["card:A::P1", "card:A::P3"]], "outer")).toEqual(ids("P2", "P3", "P1", "P4"));
});

it("先頭の端子に名前が 2 つ並んでも、名前の列はカードの上の縁から出ない", () => {
  const m = {
    containers: [],
    cards: [
      card("card:A", ["P1", "P2"].map(port)),
      ...["X", "Y"].map((id) => card(`card:${id}`, [])),
    ],
    junctions: [],
    edges: [edge("P1", "X", "P1\nB"), edge("P2", "Y", "P2")],
    legend: [],
  };
  const at = { A: [0, 0], X: [600, -40], Y: [600, 100] } as const;
  const placement = {
    absolute: new Map(Object.entries(at).map(([id, [x, y]]) => [`card:${id}`, { x, y }])),
    boxes: new Map(
      Object.entries(at).map(([id, [x, y]]) => [`card:${id}`, { x, y, width: 150, height: 52 }]),
    ),
  };
  const plan = planPorts(m, placement);
  const size = cardSizes(m, placement, plan).get("card:A");
  if (!size) throw new Error("no size");
  placement.boxes.set("card:A", { x: 0, y: 0, ...size });
  const first = (offsets?: Map<string, number>) => {
    const p = portPositions(m, placement, plan, offsets).ports;
    const [p1, p2] = [p.get("card:A::P1"), p.get("card:A::P2")];
    if (!p1 || !p2) throw new Error("no port");
    expect([p1.side, p2.side]).toEqual(["right", "right"]);
    expect(p2.y).toBeLessThan(size.height);
    return endNamesBox(p1, "right", ["P1", "B"]).y;
  };
  expect(first()).toBeGreaterThanOrEqual(0);
  // 選び直した位置でも同じ
  expect(first(new Map([["card:A::P1", 8]]))).toBeGreaterThanOrEqual(0);
});

it("戻す端子が格子の数より多くても、どれにも重ならない位置を付ける", () => {
  const names = Array.from({ length: 100 }, (_, i) => `P${i}`);
  const m = {
    ...{ containers: [], junctions: [], edges: [], legend: [] },
    cards: [card("card:A", names.map(port))],
  };
  const layout: DiagramLayout = {
    boxes: new Map([["card:A", { x: 0, y: 0, width: 150, height: 52 }]]),
    absolute: new Map([["card:A", { x: 0, y: 0 }]]),
    ports: new Map([["card:A::P0", { x: 72, y: 0, side: "top" }]]),
    ...{ taps: new Map(), routes: new Map(), labels: new Map() },
  };
  const restored = restoredPorts(m, layout);
  expect(restored.has("card:A::P0")).toBe(false);
  const spots = [...layout.ports.values(), ...restored.values()].map((p) => `${p.x},${p.y}`);
  expect(new Set(spots).size).toBe(names.length);
});
