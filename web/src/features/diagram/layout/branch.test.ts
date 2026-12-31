import { describe, expect, it } from "vitest";
import { diagramDemo } from "@/test/diagram-model";
import { slideToBranch } from "./branch";
import { JUNCTION_ANCHOR, type Pt } from "./geometry";
import { layoutModel } from "./layout";

const route = (...pts: [number, number][]): Pt[] => pts.map(([x, y]) => ({ x, y }));

describe("分岐点を線の枝分かれする所へ移す", () => {
  it("端子のすぐ下の点から同じ向きに出る 2 本が分かれる所まで進み、反対へ出る線を延ばす", () => {
    expect(
      slideToBranch([
        route([0, 8], [0, 0]),
        route([0, 8], [0, 40], [80, 40], [80, -60]),
        route([0, 8], [0, 200]),
      ]),
    ).toEqual([
      route([0, 40], [0, 0]),
      route([0, 40], [80, 40], [80, -60]),
      route([0, 40], [0, 200]),
    ]);
  });

  it("全部が同じ向きに出るときは、曲がり角の先でも、3 方向に分かれる所まで進む", () => {
    expect(
      slideToBranch([
        route([0, 0], [0, 40], [50, 40], [50, 0]),
        route([0, 0], [0, 40], [50, 40], [50, 90]),
        route([0, 0], [0, 40], [90, 40]),
      ]),
    ).toEqual([route([50, 40], [50, 0]), route([50, 40], [50, 90]), route([50, 40], [90, 40])]);
  });

  it("もう 3 方向に分かれている点と、2 本だけがつながる点は動かさない", () => {
    const three = [route([0, 0], [0, 9]), route([0, 0], [9, 0]), route([0, 0], [-9, 0])];
    expect(slideToBranch(three)).toEqual(three);
    const two = [route([0, 0], [0, 9]), route([0, 0], [0, -9])];
    expect(slideToBranch(two)).toEqual(two);
  });

  it("枝分かれする前に端子へ着く線があれば動かさない", () => {
    const routes = [route([0, 0], [0, 9]), route([0, 0], [0, 20]), route([0, 0], [0, -9])];
    expect(slideToBranch(routes)).toEqual(routes);
  });

  it("デモの太陽電池の線から中心を外すと、分岐点の中心から線が 3 方向以上に出る", {
    timeout: 30_000,
  }, async () => {
    const id = "junction:SA_BUS";
    const model = {
      ...diagramDemo,
      junctions: [{ id, net: "SA_BUS", parent: null }],
      edges: diagramDemo.edges.map((e) => {
        if (!e.nets.includes("SA_BUS")) return e;
        const panel = e.source.node === "card:PCDU" ? "target" : "source";
        return {
          ...e,
          source: { node: id, port: null },
          sourceLabel: null,
          target: e[panel],
          targetLabel: e[`${panel}Label`],
        };
      }),
    };
    const l = await layoutModel(model);
    const mine = model.edges.filter((e) => e.source.node === id);
    expect(mine.length).toBeGreaterThanOrEqual(3);
    const at = l.absolute.get(id) as Pt;
    const center = { x: at.x + JUNCTION_ANCHOR.x, y: at.y + JUNCTION_ANCHOR.y };
    const headings = new Set<string>();
    for (const e of mine) {
      const [a, b] = l.routes.get(e.id) as [Pt, Pt];
      expect(a, e.id).toEqual(center);
      headings.add(`${Math.sign(b.x - a.x)},${Math.sign(b.y - a.y)}`);
    }
    expect(headings.size).toBeGreaterThanOrEqual(3);
  });
});
