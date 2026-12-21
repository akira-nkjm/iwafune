import { expect, it } from "vitest";
import type { RequirementView } from "@/api/types";
import {
  buildRequirementGraph,
  connectedTo,
  requirementDepths,
  requirementNodeId,
} from "./requirement-graph";

const req = (id: string, extra: Partial<RequirementView> = {}): RequirementView =>
  ({
    id,
    label: id,
    statement: id,
    quantity: "Mass",
    source: null,
    derives_from: [],
    verify: {},
    ...extra,
  }) as unknown as RequirementView;

it("puts a child one column right of its deepest parent", () => {
  const reqs = [
    req("C", { derives_from: ["B", "A"] }),
    req("B", { derives_from: ["A"] }),
    req("A"),
  ];
  const d = requirementDepths(reqs);
  expect([d.get("A"), d.get("B"), d.get("C")]).toEqual([0, 1, 2]);
});

it("terminates on a cycle or a missing parent", () => {
  const reqs = [req("A", { derives_from: ["B"] }), req("B", { derives_from: ["A", "X"] })];
  const d = requirementDepths(reqs);
  expect(d.size).toBe(2);
  const g = buildRequirementGraph(reqs);
  expect(g.edges.some((e) => e.from.endsWith(":X"))).toBe(false);
});

it("lays out source | requirements | verification and links them", () => {
  const reqs = [
    req("M", { source: "S" }),
    req("R", { derives_from: ["M"], verify: { analysis: "power.sizing" } }),
  ];
  const g = buildRequirementGraph(reqs);
  const col = (id: string) => g.nodes.find((n) => n.id === id)?.column;
  expect(col("source:S")).toBe(0);
  expect(col("requirement:M")).toBe(1);
  expect(col("requirement:R")).toBe(2);
  expect(col("verify:power.sizing")).toBe(3);
  const hit = connectedTo(g, requirementNodeId("M"));
  expect([...hit].sort()).toEqual(
    ["requirement:M", "requirement:R", "source:S", "verify:power.sizing"].sort(),
  );
});
