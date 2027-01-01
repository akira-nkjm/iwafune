import { describe, expect, it } from "vitest";
import type { DesignView, NetView, PartRow } from "@/api/types";
import { fixture } from "@/test/fixture";
import { flowEdges, flowNodes, samePlace } from "./canvas/flow";
import { connectIntent } from "./editing/connect";
import { layoutModel } from "./layout/layout";
import { loosePorts } from "./layout/ports";
import { buildModel, cardNodeId, endNames, groupNodeId, ownerOf, portId, viewIdOf } from "./model";
import type { Layer } from "./power";

const both = new Set<Layer>(["power", "signal"]);

/** RW を 3 台（同じカタログ・同じ接続）にした設計 */
function withWheels(): DesignView {
  const rw = fixture.parts[0] as PartRow;
  const wheels = ["RW_X", "RW_Y", "RW_Z"].map((id) => ({ ...rw, id, catalog: "lab/rw_18mNms" }));
  const members = (n: string) =>
    fixture.nets.find((x) => x.id === n)?.members.filter((m) => m.part !== "RW_X") ?? [];
  return {
    ...fixture,
    parts: [...wheels, ...fixture.parts.slice(1)],
    nets: fixture.nets.map((n) => ({
      ...n,
      members: [
        ...members(n.id),
        ...wheels.map((w) => ({ part: w.id, port: n.kind === "power" ? "PWR" : "DATA" })),
      ],
    })),
  };
}

describe("系統図のモデル", () => {
  it("サブシステムの枠の中に部品のカード", () => {
    const m = buildModel(fixture, { layers: both, mergeSiblings: false });
    expect(m.containers.map((c) => c.id)).toEqual([
      groupNodeId("aocs"),
      groupNodeId("power"),
      groupNodeId("comm"),
    ]);
    expect(m.cards.find((c) => c.id === cardNodeId("PCDU"))?.parent).toBe(groupNodeId("power"));
  });

  it("電源は供給元から、データはマスターから星形に辺を出す", () => {
    const m = buildModel(fixture, { layers: both, mergeSiblings: false });
    const power = m.edges.filter((e) => e.layer === "power");
    expect(power.every((e) => e.source.node === cardNodeId("PCDU"))).toBe(true);
    expect(power.map((e) => e.target.node).sort()).toEqual([cardNodeId("RW_X"), cardNodeId("TRX")]);
    const signal = m.edges.filter((e) => e.layer === "signal");
    expect(signal.every((e) => e.label === "CAN")).toBe(true);
  });

  it("中心は API の hub で決める（役割名は見ない）。collects なら線は各端から中心へ", () => {
    const base = fixture.nets.find((n) => n.kind === "power") as NetView;
    const [hub, ...rest] = base.members;
    if (!hub) throw new Error("no members");
    const edgesOf = (collects: boolean) =>
      buildModel(
        { ...fixture, nets: [{ ...base, source: null, hub: { port: hub, collects } }] },
        { layers: both, mergeSiblings: false },
      ).edges;
    const out = edgesOf(false);
    expect(out.every((e) => e.source.node === cardNodeId(hub.part))).toBe(true);
    const into = edgesOf(true);
    expect(into.every((e) => e.target.node === cardNodeId(hub.part))).toBe(true);
    expect(into.length).toBe(rest.length);
    const none = buildModel(
      { ...fixture, nets: [{ ...base, source: null, hub: null }] },
      { layers: both, mergeSiblings: false },
    );
    expect(none.junctions.map((j) => j.net)).toEqual(rest.length > 1 ? [base.id] : []);
  });

  it("層を切り替えると、その層の辺だけ（凡例も）", () => {
    const m = buildModel(fixture, { layers: new Set<Layer>(["signal"]), mergeSiblings: false });
    expect(m.edges.every((e) => e.layer === "signal")).toBe(true);
    expect(m.legend).toEqual([]);
  });

  it("同種をまとめると、同じカタログ・同じ接続の兄弟は ×N の 1 枚になり、辺もまとまる", () => {
    const d = withWheels();
    const merged = buildModel(d, { layers: both, mergeSiblings: true });
    const card = merged.cards.find((c) => c.members.length === 3);
    expect(card?.label).toBe("RW");
    expect(card?.count).toBe(3);
    expect(
      merged.edges.filter((e) => e.target.node === card?.id && e.layer === "power"),
    ).toHaveLength(1);
    const apart = buildModel(d, { layers: both, mergeSiblings: false });
    expect(apart.cards.filter((c) => c.label.startsWith("RW_"))).toHaveLength(3);
  });

  it("同じ 2 枚の間の同じプロトコルの辺は 1 本にまとめて ×N", () => {
    const d: DesignView = {
      ...fixture,
      nets: [
        ...fixture.nets,
        {
          ...(fixture.nets[1] as DesignView["nets"][number]),
          id: "CAN2",
          master: { part: "PCDU", port: "CAN1" },
          members: [
            { part: "PCDU", port: "CAN1" },
            { part: "TRX", port: "CAN" },
          ],
        },
      ],
    };
    const m = buildModel(d, { layers: new Set<Layer>(["signal"]), mergeSiblings: false });
    const e = m.edges.find((x) => x.target.node === cardNodeId("TRX"));
    expect(e?.label).toBe("CAN×2");
    expect(e?.nets).toEqual(["CAN", "CAN2"]);
  });
});

it("カードも枠も名前ではなく API の系で色を決める", () => {
  const design = {
    ...fixture,
    parts: fixture.parts.map((p) => ({ ...p, system: "payload" as const })),
    tree: fixture.tree.map((n) => ({ ...n, system: "payload" as const })),
  };
  const model = buildModel(design, { layers: both, mergeSiblings: false });
  expect(model.cards.every((c) => c.tone === "rose")).toBe(true);
  expect(model.containers.every((c) => c.tone === "rose")).toBe(true);
});

it("まとめた 1 枚だけを入れた入れ子の枠は外し、カードを系の枠にじかに置く", () => {
  const base = withWheels();
  const aocs = base.tree.find((n) => n.id === "aocs");
  if (!aocs) throw new Error("fixture");
  // RW の 3 台を、AOCS の下のグループ `RW` に入れた設計
  const grouped: DesignView = {
    ...base,
    parts: base.parts.map((p) => (p.id.startsWith("RW_") ? { ...p, parent: "RW" } : p)),
    tree: [
      ...base.tree
        .filter((n) => !n.id.startsWith("RW_"))
        .map((n) => (n.id === "aocs" ? { ...n, children: ["RW"] } : n)),
      {
        ...aocs,
        id: "RW",
        label: "RW",
        label_en: "RW",
        parent: "aocs",
        children: ["RW_X", "RW_Y", "RW_Z"],
      },
      ...["RW_X", "RW_Y", "RW_Z"].map((id) => ({
        ...aocs,
        id,
        node: "part" as const,
        label: id,
        label_en: id,
        parent: "RW",
        children: [],
      })),
    ],
  };
  const merged = buildModel(grouped, { layers: both, mergeSiblings: true });
  expect(merged.containers.map((c) => c.id)).not.toContain(groupNodeId("RW"));
  const card = merged.cards.find((c) => c.members.includes("RW_X"));
  expect(card?.members).toHaveLength(3);
  expect(card?.parent).toBe(groupNodeId("aocs"));
  // まとめないときは 3 枚あるので、枠を残す
  const apart = buildModel(grouped, { layers: both, mergeSiblings: false });
  expect(apart.containers.map((c) => c.id)).toContain(groupNodeId("RW"));
});

describe("未接続のポート", () => {
  it("単一部品のカードは、ネットに入っていない名前付きポートも残す（そこから新しいネットを作れる）", () => {
    const withSpare: DesignView = {
      ...fixture,
      parts: fixture.parts.map((p) =>
        p.id === "PCDU" ? { ...p, ports: [...p.ports, { id: "SPARE", net: null }] } : p,
      ),
    };
    const m = buildModel(withSpare, { layers: both, mergeSiblings: false });
    const card = m.cards.find((c) => c.id === cardNodeId("PCDU"));
    expect(card?.ports.map((p) => p.port)).toContain("SPARE");
    expect(card?.bundled).toBeUndefined();
  });

  it("まとめた線（×N）に入ったポートは、端子を残さず名前だけを線の端に書く", () => {
    // 名前の「,」は区切りとして読まない（手で書いた設計にはある）
    const can = fixture.nets.find((n) => n.id === "CAN") as NetView;
    const b1 = { part: "PCDU", port: "CAN,B" };
    const b2 = { part: "TRX", port: "CAN,B" };
    const design: DesignView = {
      ...fixture,
      parts: fixture.parts.map((p) =>
        p.id === "PCDU" || p.id === "TRX"
          ? {
              ...p,
              ports: [
                ...p.ports,
                { id: "CAN,B", net: "CAN2" },
                ...(p.id === "TRX" ? [{ id: "SPARE", net: null }] : []),
              ],
            }
          : p,
      ),
      nets: [
        ...fixture.nets,
        { ...can, id: "CAN2", master: b1, hub: { port: b1, collects: false }, members: [b1, b2] },
      ],
    };
    const m = buildModel(design, { layers: both, mergeSiblings: false });
    const wire = m.edges.find((e) => e.nets.includes("CAN2"));
    expect(wire?.label).toBe("CAN×2");
    expect(endNames(wire?.targetLabel ?? "")).toEqual(["CAN", "CAN,B"]);
    const trx = m.cards.find((c) => c.id === cardNodeId("TRX"));
    // 線の付いた端子と未接続の端子は残り、線をまとめて端の無くなった端子だけが消える
    expect(trx?.ports.map((p) => p.port)).toEqual(["PWR", "CAN", "RF", "SPARE"]);
    expect(trx?.bundled).toEqual(["CAN,B"]);
  });

  it("まとめた線の相手を系ごと隠したら、まとめたポートの端子も残す（線も名前も出ないため）", () => {
    const can = fixture.nets.find((n) => n.id === "CAN") as NetView;
    const b1 = { part: "PCDU", port: "CAN_B" };
    const b2 = { part: "TRX", port: "CAN_B" };
    const design: DesignView = {
      ...fixture,
      parts: fixture.parts.map((p) =>
        p.id === "PCDU" || p.id === "TRX"
          ? { ...p, ports: [...p.ports, { id: "CAN_B", net: "CAN2" }] }
          : p,
      ),
      nets: [
        ...fixture.nets,
        { ...can, id: "CAN2", master: b1, hub: { port: b1, collects: false }, members: [b1, b2] },
      ],
    };
    const pcdu = (hidden: "aocs" | "comm") =>
      buildModel(design, {
        layers: both,
        mergeSiblings: false,
        hiddenSystems: new Set([hidden]),
      }).cards.find((c) => c.id === cardNodeId("PCDU"));
    expect(pcdu("comm")?.ports.map((p) => p.port)).toContain("CAN_B");
    expect(pcdu("comm")?.bundled).toBeUndefined();
    expect(pcdu("aocs")?.ports.map((p) => p.port)).not.toContain("CAN_B");
    expect(pcdu("aocs")?.bundled).toEqual(["CAN_B"]);
    // 隠した線の名前（CAN_B）は、同じ端子から出て残る線に書かない
    const at = `${cardNodeId("PCDU")}::CAN1`;
    const left = buildModel(design, {
      layers: both,
      mergeSiblings: false,
      hiddenSystems: new Set(["comm"]),
    }).edges.flatMap((e) => [
      ...(e.source.port === at ? [e.sourceLabel] : []),
      ...(e.target.port === at ? [e.targetLabel] : []),
    ]);
    expect(left.length).toBeGreaterThan(0);
    for (const label of left) expect(label).toBe("CAN1");
  });

  it("まとめた線と同じ端子から出るほかの線にも、端の名前を全部書く（短い名前が重なって隠さない）", () => {
    const can = fixture.nets.find((n) => n.id === "CAN") as NetView;
    const b1 = { part: "PCDU", port: "CAN_B" };
    const b2 = { part: "TRX", port: "CAN_B" };
    const addPort = (id: string) => (p: PartRow) =>
      p.id === id ? { ...p, ports: [...p.ports, { id: "CAN_B", net: "CAN2" }] } : p;
    const design: DesignView = {
      ...fixture,
      parts: fixture.parts.map(addPort("PCDU")).map(addPort("TRX")),
      nets: [
        ...fixture.nets,
        { ...can, id: "CAN2", master: b1, hub: { port: b1, collects: false }, members: [b1, b2] },
      ],
    };
    const m = buildModel(design, { layers: both, mergeSiblings: false });
    const at = `${cardNodeId("PCDU")}::CAN1`;
    const shared = m.edges.flatMap((e) => [
      ...(e.source.port === at ? [e.sourceLabel] : []),
      ...(e.target.port === at ? [e.targetLabel] : []),
    ]);
    expect(shared.length).toBeGreaterThan(1);
    for (const label of shared) expect(endNames(label ?? "")).toEqual(["CAN1", "CAN_B"]);
  });
});

/** 電源系の下に入れ子のグループ `bus` を作り、PCDU と TRX を入れた設計（RW_X は枠の外） */
function withBus(): DesignView {
  const move = (id: string) => (id === "PCDU" || id === "TRX" ? "bus" : null);
  return {
    ...fixture,
    parts: fixture.parts.map((p) => (move(p.id) ? { ...p, parent: "bus" } : p)),
    tree: [
      ...fixture.tree.map((n) =>
        move(n.id)
          ? { ...n, parent: "bus" }
          : n.id === "power"
            ? { ...n, children: ["bus"] }
            : n.id === "comm"
              ? { ...n, children: [] }
              : n,
      ),
      {
        id: "bus",
        node: "group" as const,
        label_en: null,
        system: "power",
        label: "BUS",
        parent: "power",
        children: ["PCDU", "TRX"],
      },
    ],
  };
}

describe("グループをたたむ", () => {
  const open = (folded: string[]) =>
    buildModel(withBus(), {
      layers: both,
      mergeSiblings: false,
      foldedGroups: new Set(folded),
    });

  it("たたまなければ枠と部品のカードのまま", () => {
    const m = open([]);
    expect(m.containers.map((c) => c.id)).toContain(groupNodeId("bus"));
    expect(m.cards.some((c) => c.folded)).toBe(false);
  });

  it("たたむと枠と中のカードが 1 枚のカードになり、部品の数を持つ", () => {
    const m = open(["bus"]);
    expect(m.containers.map((c) => c.id)).not.toContain(groupNodeId("bus"));
    const card = m.cards.find((c) => c.folded);
    expect(card?.id).toBe(cardNodeId("bus"));
    expect(card?.folded).toEqual({ group: "bus", parts: 2 });
    expect(card?.parent).toBe(groupNodeId("power"));
    expect(m.cards.map((c) => c.id)).not.toContain(cardNodeId("PCDU"));
  });

  it("中の部品につながる線はたたんだカードの端子（ネットごと）につなぎ替え、中だけの線は消える", () => {
    const m = open(["bus"]);
    const bus = cardNodeId("bus");
    expect(m.edges.length).toBeGreaterThan(0);
    for (const e of m.edges) {
      expect(e.source.node).not.toBe(e.target.node);
      for (const end of [e.source, e.target])
        if (end.node === bus) expect(end.port?.startsWith(`inner:${bus}::`)).toBe(true);
    }
    const touching = m.edges.filter((e) => e.source.node === bus || e.target.node === bus);
    expect(touching.length).toBeGreaterThan(0);
    const ports = new Set(m.cards.find((c) => c.id === bus)?.ports.map((p) => p.id));
    for (const e of touching)
      for (const end of [e.source, e.target])
        if (end.node === bus) expect(ports.has(end.port ?? "")).toBe(true);
  });

  it("系の枠（入れ子でない枠）はたためない", () => {
    const m = open(["power"]);
    expect(m.containers.map((c) => c.id)).toContain(groupNodeId("power"));
    expect(m.cards.some((c) => c.folded)).toBe(false);
  });

  it("同種をまとめて 1 枚だけの枠でも、たたんだ枠は外さずカードにする", () => {
    const m = buildModel(withBus(), {
      layers: both,
      mergeSiblings: true,
      foldedGroups: new Set(["bus"]),
    });
    expect(m.cards.find((c) => c.folded)?.id).toBe(cardNodeId("bus"));
  });

  it("隠した系の部品につながる線は、たたんでも出さない", () => {
    const m = buildModel(withBus(), {
      layers: both,
      mergeSiblings: false,
      hiddenSystems: new Set(["comm"]),
      foldedGroups: new Set(["bus"]),
    });
    expect(m.edges.length).toBeGreaterThan(0);
    expect(m.edges.every((e) => !e.ends.includes("TRX"))).toBe(true);
  });

  it("隠した系の部品が中心の線は、たたむと残りの端どうしの線にならない", () => {
    const d = withBus();
    const can = d.nets.find((n) => n.id === "CAN") as NetView;
    const trx = can.members.find((m) => m.part === "TRX");
    if (!trx) throw new Error("no TRX");
    const design = {
      ...d,
      nets: d.nets.map((n) => (n.id === "CAN" ? { ...n, hub: { port: trx, collects: false } } : n)),
    };
    const edges = (folded: string[]) =>
      buildModel(design, {
        layers: both,
        mergeSiblings: false,
        hiddenSystems: new Set(["comm"]),
        foldedGroups: new Set(folded),
      }).edges.filter((e) => e.nets.includes("CAN"));
    expect(edges([])).toEqual([]);
    expect(edges(["bus"])).toEqual([]);
  });

  it("系を隠して線が出なくなったポートは、相手のグループをたたんでも同じ（線の無いポートと区別する）", () => {
    const d = withBus();
    const can = d.nets.find((n) => n.id === "CAN") as NetView;
    const end = (part: string) => {
      const m = can.members.find((x) => x.part === part);
      if (!m) throw new Error(`no ${part}`);
      return m;
    };
    const hub = { port: end("TRX"), collects: false };
    const hiddenEnds = (net: NetView, folded: string[]) =>
      buildModel(
        { ...d, nets: d.nets.map((n) => (n.id === "CAN" ? net : n)) },
        {
          layers: both,
          mergeSiblings: false,
          hiddenSystems: new Set(["comm"]),
          foldedGroups: new Set(folded),
        },
      ).cards.find((c) => c.id === cardNodeId("RW_X"))?.hiddenEnds;
    // 隠した系の部品がハブのネットと、隠した系の部品とだけつながるネット
    for (const net of [
      { ...can, hub },
      { ...can, hub: null, members: [end("RW_X"), end("TRX")] },
    ]) {
      expect(hiddenEnds(net, [])).toContain(portId(cardNodeId("RW_X"), "DATA"));
      expect(hiddenEnds(net, ["bus"])).toEqual(hiddenEnds(net, []));
    }
  });

  it("たたんだカードに接する線は、外側の部品も切り離せない", () => {
    const m = open(["bus"]);
    for (const e of m.edges)
      if (e.source.node === cardNodeId("bus") || e.target.node === cardNodeId("bus"))
        expect(e.detach).toBeNull();
  });
});

/** PCDU を組立品にし、TRX を中に入れた設計。RW_X は外。どちらも P5V と CAN につながる */
function withAssembly(): DesignView {
  return {
    ...fixture,
    parts: fixture.parts.map((p) => (p.id === "TRX" ? { ...p, parent: "PCDU" } : p)),
    tree: fixture.tree.map((n) =>
      n.id === "TRX"
        ? { ...n, parent: "PCDU" }
        : n.id === "PCDU"
          ? { ...n, children: ["TRX"] }
          : n.id === "comm"
            ? { ...n, children: [] }
            : n,
    ),
  };
}

describe("組立品をたたむ", () => {
  const id = cardNodeId("PCDU");
  const build = (design: DesignView, folded: string[], hidden: string[] = []) =>
    buildModel(design, {
      layers: both,
      mergeSiblings: false,
      foldedGroups: new Set(folded),
      hiddenSystems: new Set(hidden) as never,
    });
  /** 組立品自身を、すべてのネットから外した設計 */
  const withoutOwnNets = (): DesignView => {
    const d = withAssembly();
    return {
      ...d,
      nets: d.nets.map((n) => ({
        ...n,
        hub: n.hub?.port.part === "PCDU" ? null : n.hub,
        members: n.members.filter((m) => m.part !== "PCDU"),
      })),
    };
  };

  it("中のカードごと 1 枚になり、開くと元に戻る", () => {
    const open = build(withAssembly(), []).cards;
    expect(open.find((c) => c.id === id)?.assembly).toBe(true);
    expect(open.map((c) => c.id)).toContain(cardNodeId("TRX"));
    const cards = build(withAssembly(), ["PCDU"]).cards;
    const card = cards.find((c) => c.id === id);
    expect(card?.assembly).toBe(false);
    expect(card?.folded).toEqual({ group: "PCDU", parts: 1, part: "PCDU" });
    expect(card?.parent).toBe(groupNodeId("power"));
    expect(card?.members).toEqual(["PCDU", "TRX"]);
    expect(cards.map((c) => c.id)).not.toContain(cardNodeId("TRX"));
  });

  it("組立品自身のポートは名前のまま残し、同じネットの中の部品もそこに合わせる", () => {
    const m = build(withAssembly(), ["PCDU"]);
    const own = fixture.parts.find((p) => p.id === "PCDU")?.ports.map((p) => p.id);
    const card = m.cards.find((c) => c.id === id);
    const connected = withAssembly().nets.flatMap((n) => n.members);
    const shown = card?.ports ?? [];
    expect(shown.filter((p) => !p.inner).map((p) => p.port)).toEqual(
      own?.filter((p) => !(card?.bundled ?? []).includes(p)),
    );
    // 自身のポートと同じネットには、中の部品の端子を別に出さない
    for (const p of shown.filter((x) => x.inner)) {
      const net = fixture.nets.find((n) => n.id === p.port);
      expect(net?.members.some((x) => x.part === "PCDU")).toBe(false);
    }
    expect(connected.length).toBeGreaterThan(0);
    for (const e of m.edges) expect(e.source.node).not.toBe(e.target.node);
    const power = m.edges.find((e) => e.layer === "power");
    expect(power?.ends.startsWith("PCDU.")).toBe(true);
    // 中の部品も合流している線は、切り離せない
    expect(power?.detach).toBeNull();
  });

  it("組立品がネットにつながっていなくても、中の部品の線はネットの端子につながる", () => {
    const m = build(withoutOwnNets(), ["PCDU"]);
    const inner = m.cards.find((c) => c.id === id)?.ports.filter((p) => p.inner) ?? [];
    expect(inner.length).toBeGreaterThan(0);
    const ports = new Set(inner.map((p) => p.id));
    const touching = m.edges.flatMap((e) => [e.source, e.target]).filter((e) => e.node === id);
    expect(touching.length).toBeGreaterThan(0);
    for (const e of touching) expect(ports.has(e.port ?? "")).toBe(true);
  });

  it.each(["", "net:", "inner:"])(
    "ポートの名前が「%s<ネット>」でも、端子は混ざらない",
    (prefix) => {
      const d = withoutOwnNets();
      const net = d.nets.find((n) => n.members.some((m) => m.part === "TRX")) as NetView;
      const design = {
        ...d,
        parts: d.parts.map((p) =>
          p.id === "PCDU"
            ? {
                ...p,
                ports: [
                  { ...(p.ports[0] as PartRow["ports"][number]), id: prefix + net.id, net: null },
                ],
              }
            : p,
        ),
      } as DesignView;
      const ports = build(design, ["PCDU"]).cards.find((c) => c.id === id)?.ports ?? [];
      expect(ports.filter((p) => !p.inner).map((p) => p.port)).toEqual([prefix + net.id]);
      expect(ports.filter((p) => p.inner).map((p) => p.port)).toContain(net.id);
      expect(new Set(ports.map((p) => p.id)).size).toBe(ports.length);
    },
  );

  it("自身のポートからはドラッグで接続でき、中の部品の端子からはできない", () => {
    const m = build(withoutOwnNets(), ["PCDU"]);
    const card = m.cards.find((c) => c.id === id);
    if (!card) throw new Error("no card");
    expect(ownerOf(card)).toBe("PCDU");
    const own = card.ports.find((p) => !p.inner);
    const inner = card.ports.find((p) => p.inner);
    const wheel = m.cards.find((c) => c.id === cardNodeId("RW_X"));
    const to = { target: cardNodeId("RW_X"), targetHandle: wheel?.ports[0]?.id ?? null };
    expect(connectIntent(m, { source: id, sourceHandle: own?.id ?? null, ...to }).kind).not.toBe(
      "invalid",
    );
    expect(connectIntent(m, { source: id, sourceHandle: inner?.id ?? null, ...to }).kind).toBe(
      "invalid",
    );
  });

  it("まとめた線に入った中の部品の端子は、つなげるポートとして出さない", () => {
    const d = withoutOwnNets();
    // TRX と RW_X を結ぶ信号のネットを 2 本にする（同じプロトコルなので 1 本の線にまとまる）
    const can = d.nets.find((n) => n.id === "CAN") as NetView;
    const m = build({ ...d, nets: [...d.nets, { ...can, id: "CAN2" }] }, ["PCDU"]);
    const card = m.cards.find((c) => c.id === id);
    expect(card?.bundledInner).toEqual(["CAN2"]);
    expect(card?.bundled ?? []).toEqual([]);
    const wheel = m.cards.find((c) => c.id === cardNodeId("RW_X"));
    const intent = connectIntent(m, {
      source: cardNodeId("RW_X"),
      sourceHandle: wheel?.ports[0]?.id ?? null,
      target: id,
      targetHandle: `${id}::CAN2`,
    });
    expect(intent.kind).toBe("invalid");
  });

  it("組立品の系を隠すと、中の部品が残っても自身のポートは出さない", () => {
    const m = build(withAssembly(), ["PCDU"], ["power"]);
    const card = m.cards.find((c) => c.id === id);
    expect(card).toBeDefined();
    expect(card?.ports.every((p) => p.inner)).toBe(true);
  });

  it("外側のグループをたたむと、たたんだ組立品も一緒に入る", () => {
    const d = withAssembly();
    const design: DesignView = {
      ...d,
      parts: d.parts.map((p) => (p.id === "PCDU" ? { ...p, parent: "bus" } : p)),
      tree: [
        ...d.tree.map((n) =>
          n.id === "PCDU"
            ? { ...n, parent: "bus" }
            : n.id === "power"
              ? { ...n, children: ["bus"] }
              : n,
        ),
        {
          id: "bus",
          node: "group" as const,
          label_en: null,
          system: "power",
          label: "BUS",
          parent: "power",
          children: ["PCDU"],
        },
      ],
    };
    const folded = build(design, ["bus", "PCDU"]).cards.filter((c) => c.folded);
    expect(folded.map((c) => c.folded)).toEqual([{ group: "bus", parts: 2 }]);
  });

  /** 組立品 PCDU の下にグループ BRD があり、TRX はその中にある設計。`direct` なら RW_X を PCDU の直下にも置く */
  const withInnerGroup = (direct: boolean): DesignView => {
    const d = withAssembly();
    const kids = direct ? ["RW_X", "BRD"] : ["BRD"];
    const parentOf: Record<string, string> = { TRX: "BRD", ...(direct ? { RW_X: "PCDU" } : {}) };
    return {
      ...d,
      parts: d.parts.map((p) => ({ ...p, parent: parentOf[p.id] ?? p.parent })),
      tree: [
        ...d.tree.map((n) => ({
          ...n,
          parent: parentOf[n.id] ?? n.parent,
          children: n.id === "PCDU" ? kids : n.children.filter((c) => parentOf[c] === undefined),
        })),
        {
          id: "BRD",
          node: "group" as const,
          label: "BRD",
          label_en: null,
          system: "power",
          parent: "PCDU",
          children: ["TRX"],
        },
      ],
    };
  };

  it.each([true, false])("中のグループの部品も一緒に 1 枚に入る（直下の部品: %s）", (direct) => {
    const design = withInnerGroup(direct);
    const open = build(design, []);
    expect(open.containers.find((c) => c.id === groupNodeId("BRD"))?.parent ?? id).toBe(id);
    expect(open.cards.find((c) => c.id === id)?.assembly).toBe(true);
    const m = build(design, ["PCDU"]);
    const inside = direct ? ["RW_X", "TRX"] : ["TRX"];
    const card = m.cards.find((c) => c.id === id);
    expect(card?.folded).toEqual({ group: "PCDU", parts: inside.length, part: "PCDU" });
    expect(card?.members.toSorted()).toEqual(["PCDU", ...inside]);
    for (const part of inside) expect(m.cards.map((c) => c.id)).not.toContain(cardNodeId(part));
    expect(m.containers.map((c) => c.id)).not.toContain(groupNodeId("BRD"));
  });

  it("組立品の中のグループの枠は、組立品の中に並び、親が先に来る", async () => {
    // BRD にカードが 2 枚あり、枠が残る
    const d = withInnerGroup(false);
    const design: DesignView = {
      ...d,
      parts: d.parts.map((p) => (p.id === "RW_X" ? { ...p, parent: "BRD" } : p)),
      tree: d.tree.map((n) =>
        n.id === "RW_X"
          ? { ...n, parent: "BRD" }
          : n.id === "BRD"
            ? { ...n, children: ["TRX", "RW_X"] }
            : { ...n, children: n.children.filter((c) => c !== "RW_X") },
      ),
    };
    const m = build(design, []);
    const layout = await layoutModel(m);
    const nodes = flowNodes(m, layout, new Map(), { onResized: () => {} });
    const index = new Map(nodes.map((n, i) => [n.id, i]));
    for (const n of nodes)
      if (n.parentId) expect(index.get(n.parentId)).toBeLessThan(index.get(n.id) ?? -1);
    const frame = layout.boxes.get(groupNodeId("BRD"));
    const outer = layout.boxes.get(id);
    if (!frame || !outer) throw new Error("no box");
    expect(nodes.find((n) => n.id === groupNodeId("BRD"))?.parentId).toBe(id);
    expect(frame.x + frame.width).toBeLessThanOrEqual(outer.width);
    expect(frame.y + frame.height).toBeLessThanOrEqual(outer.height);
    const folded = build(design, ["PCDU"]);
    expect(folded.cards.find((c) => c.id === id)?.folded?.parts).toBe(2);
    expect(folded.containers.map((c) => c.id)).not.toContain(groupNodeId("BRD"));
  });

  it("組立品の未接続のポートは、同じ名前の中のネットの相手を隠しても、未接続のまま", () => {
    const d = withoutOwnNets();
    const design = {
      ...d,
      parts: d.parts.map((p) =>
        p.id === "PCDU"
          ? { ...p, ports: [{ ...(p.ports[0] as PartRow["ports"][number]), id: "CAN", net: null }] }
          : p,
      ),
    } as DesignView;
    const others = new Set(
      d.parts.filter((p) => p.id !== "PCDU" && p.id !== "TRX").flatMap((p) => p.system ?? []),
    );
    const m = build(design, ["PCDU"], [...others]);
    const card = m.cards.find((c) => c.id === id);
    const inner = card?.ports.find((p) => p.inner && p.port === "CAN");
    expect(card?.hiddenEnds).toContain(inner?.id);
    expect(card?.hiddenEnds).not.toContain(portId(id, "CAN"));
    expect(loosePorts(m).has(portId(id, "CAN"))).toBe(true);
  });

  it("中の部品に触れない線は、同じネットの別の線が中につながっていても切り離せる", () => {
    const d = withoutOwnNets();
    const can = d.nets.find((n) => n.id === "CAN") as NetView;
    const rw = can.members.find((m) => m.part === "RW_X");
    const trx = can.members.find((m) => m.part === "TRX");
    if (!rw || !trx) throw new Error("fixture");
    const extra = { ...rw, part: "RW_Z" };
    const net = { ...can, members: [rw, trx, extra], hub: { port: rw, collects: false } };
    const wheel = d.parts.find((p) => p.id === "RW_X") as PartRow;
    const node = d.tree.find((n) => n.id === "RW_X") as DesignView["tree"][number];
    const design = {
      ...d,
      parts: [...d.parts, { ...wheel, id: "RW_Z" }],
      tree: [...d.tree, { ...node, id: "RW_Z" }],
      nets: [net],
    };
    const m = build(design, ["PCDU"]);
    const to = (node: string) =>
      m.edges.find((e) => [e.source.node, e.target.node].includes(node) && e.nets.includes("CAN"));
    expect(to(cardNodeId("RW_Z"))?.detach).toEqual({ part: "RW_Z", port: rw.port });
    expect(to(id)?.detach).toBeNull();
  });

  it("動かしたカードの場所が変わったかは、カードと、囲む枠すべての位置と大きさで見る", () => {
    const m = build(withAssembly(), ["PCDU"]);
    const parent = m.cards.find((c) => c.id === id)?.parent;
    if (!parent) throw new Error("fixture");
    const other = m.cards.find((c) => c.id !== id && c.parent !== id);
    const row = (node: string, x: number, w: number | null = null) =>
      [viewIdOf(node), { id: viewIdOf(node), x, y: 0, w, h: null }] as const;
    const from = new Map([row(id, 10), row(parent, 20, 300)]);
    const same = (...rows: ReturnType<typeof row>[]) =>
      samePlace(m, id, from, new Map([...from, ...rows]));
    expect(same()).toBe(true);
    expect(same(row(other?.id ?? "", 90))).toBe(true);
    expect(same(row(id, 11))).toBe(false);
    expect(same(row(parent, 21, 300))).toBe(false);
    expect(same(row(parent, 20, 200))).toBe(false);
    expect(samePlace(m, id, from, undefined)).toBe(false);
  });

  it("手で置いたたたんだカードは、端のカードを選んで上がった線よりも手前に出る", async () => {
    const m = build(withAssembly(), ["PCDU"]);
    const layout = await layoutModel(m);
    const saved = new Map([["PCDU", { id: "PCDU", x: 0, y: 0, w: null, h: null }]]);
    const nodes = flowNodes(m, layout, saved, { onResized: () => {} });
    const z = (node: string) => nodes.find((n) => n.id === node)?.zIndex ?? 0;
    // React Flow は選んだノードを 1000 上げ、線の順に端のノードの順の大きいほうを足す
    const edges = flowEdges(m, layout, saved);
    expect(edges.length).toBeGreaterThan(0);
    for (const e of edges)
      for (const picked of [e.source, e.target]) {
        const end = (n: string) => z(n) + (n === picked ? 1000 : 0);
        const line = (e.zIndex ?? 0) + Math.max(end(e.source), end(e.target));
        expect(line).toBeLessThan(end(id));
      }
  });

  it("枠の中でも外でも、分岐点は、端のカードを選んで上がった線よりも手前に出る", async () => {
    const design = withWheels();
    const hubless = (members: (m: NetView["members"][number]) => boolean): DesignView => ({
      ...design,
      nets: design.nets
        .filter((n) => n.kind === "power")
        .map((n) => ({ ...n, source: null, hub: null, members: n.members.filter(members) })),
    });
    for (const [d, parent] of [
      [hubless((m) => m.part.startsWith("RW_")), groupNodeId("aocs")],
      [hubless(() => true), null],
    ] as const) {
      const m = buildModel(d, { layers: both, mergeSiblings: false });
      const junction = m.junctions[0];
      expect(junction?.parent).toBe(parent);
      const layout = await layoutModel(m);
      const nodes = flowNodes(m, layout, new Map(), { onResized: () => {} });
      const z = (node: string) => nodes.find((n) => n.id === node)?.zIndex ?? 0;
      const edges = flowEdges(m, layout, new Map()).filter((e) => e.source === junction?.id);
      expect(edges.length).toBeGreaterThanOrEqual(3);
      for (const e of edges)
        for (const picked of [null, e.target]) {
          // 枠の中にある端だけ、その順を線に足す
          const ends = [
            parent === null ? 0 : z(e.source),
            z(e.target) + (picked === e.target ? 1000 : 0),
          ];
          expect((e.zIndex ?? 0) + Math.max(...ends)).toBeLessThan(z(e.source));
        }
    }
  });
});
