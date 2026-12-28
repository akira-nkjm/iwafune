import type { ComponentProps, ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PartRow, ValueData, ValueView } from "@/api/types";
import { getT } from "@/i18n";
import { Th } from "@/kit/table/Th";
import { useTableSort } from "@/kit/table/useTableSort";
import { findElement, fire } from "@/test/elements";
import { fixture, qv } from "@/test/fixture";
import { PartsTable } from "./PartsTable";
import { partsComparators } from "./parts-sort";

// 既存の node 環境のヘルパーで操作し、再描画間の React state を保持する。
const state = vi.hoisted(() => ({ value: null as unknown }));
vi.mock("react", async (original) => ({
  ...(await original<typeof import("react")>()),
  useState: () => [
    state.value,
    (update: (current: unknown) => unknown) => {
      state.value = update(state.value);
    },
  ],
}));
vi.mock("@/i18n", async (original) => ({
  ...(await original<typeof import("@/i18n")>()),
  useT: () => getT(),
}));

function value(data: ValueData): ValueView {
  return {
    ...fixture.parts[0]!.values.mass!,
    attr: "mass",
    value: data,
    origin: data.type === "unset" ? "unset" : "override",
    display: "quantity",
  };
}
const scalar = (si: number) =>
  value({ type: "scalar", nominal: qv(si * 1000, "g", "Mass", si), min: null, max: null });
const quantities = [
  value({ type: "range", min: qv(10, "kg", "Mass"), max: qv(100, "kg", "Mass") }),
  scalar(2),
  value({ type: "by_state", states: { idle: qv(0, "kg", "Mass"), peak: qv(2, "kg", "Mass") } }),
  undefined,
  value({ type: "unset" }),
];
const items: PartRow[] = ["part10", "Part2", "part2", "empty", "unset"].map((id, i) => ({
  ...fixture.parts[0]!,
  id,
  system: i < 3 ? fixture.defs.systems[i === 0 ? 1 : 0]! : null,
  kind: i < 3 ? (i === 0 ? "kind10" : i === 1 ? "Kind2" : "kind2") : null,
  catalog: i < 3 ? (i === 0 ? "item10" : i === 1 ? "Item2" : "item2") : null,
  count: [10, 2, 2, 0, 1][i]!,
  // 質量・電力の未設定も含めた件数（最後の部品は 1 + 2）
  unset_count: [10, 2, 2, 0, 3][i]!,
  diagnostics: [
    { errors: 2, warnings: 0, infos: 0 },
    { errors: 1, warnings: 0, infos: 0 },
    { errors: 1, warnings: 1, infos: 0 },
    { errors: 0, warnings: 0, infos: 0 },
    { errors: 0, warnings: 1, infos: 0 },
  ][i]!,
  values: {
    ...(quantities[i] ? { mass: quantities[i], power: quantities[i] } : {}),
    ...Object.fromEntries(
      Array.from({ length: [10, 2, 2, 0, 1][i]! }, (_, n) => [
        `unset${n}`,
        value({ type: "unset" }),
      ]),
    ),
  },
}));
const design = { ...fixture, parts: items };
const comparators = partsComparators(design);
type Column = keyof typeof comparators;
const cases: [Column, number[], number[]][] = [
  ["id", [3, 1, 2, 0, 4], [4, 0, 1, 2, 3]],
  ...(["group", "kind", "catalog", "mass", "power"] as const).map(
    (key): [Column, number[], number[]] => [key, [1, 2, 0, 3, 4], [0, 1, 2, 3, 4]],
  ),
  ["count", [3, 4, 1, 2, 0], [0, 1, 2, 4, 3]],
  ["unset", [3, 1, 2, 4, 0], [0, 4, 1, 2, 3]],
  ["diagnostics", [3, 4, 1, 2, 0], [0, 2, 1, 4, 3]],
];

function click(node: ReactNode) {
  const button = findElement(node, (p) => p.type === "button");
  if (!button) throw new Error("missing sort button");
  fire(button, "onClick");
}
function render(column: Column) {
  // biome-ignore lint/correctness/useHookAtTopLevel: React state is mocked for the node test harness.
  const result = useTableSort(items, comparators);
  return { ...result, header: Th({ ...result.headerProps(column), children: column }) };
}
const ids = (rows: readonly PartRow[]) => rows.map((p) => p.id);
const expected = (indices: number[]) => indices.map((i) => items[i]!.id);

beforeEach(() => {
  state.value = null;
});
describe("parts table sorting", () => {
  it.each(cases)(
    "%s cycles ascending, descending, original with stable ties",
    (column, asc, desc) => {
      let result = render(column);
      expect(ids(result.rows)).toEqual(ids(items));
      for (const [direction, order] of [
        ["ascending", asc],
        ["descending", desc],
        ["none", [0, 1, 2, 3, 4]],
      ] as const) {
        click(result.header);
        result = render(column);
        expect(ids(result.rows)).toEqual(expected([...order]));
        expect(result.header.props["aria-sort"]).toBe(direction);
        const markup = renderToStaticMarkup(
          <table>
            <thead>
              <tr>{result.header}</tr>
            </thead>
          </table>,
        );
        expect(markup).toContain(`aria-sort="${direction}"`);
        expect(markup).toContain('<button type="button"');
      }
      expect(ids(items)).toEqual(["part10", "Part2", "part2", "empty", "unset"]);
    },
  );

  it("switches column to ascending and resets the previous aria-sort", () => {
    click(render("mass").header);
    click(render("mass").header);
    click(render("kind").header);
    expect(render("kind").header.props["aria-sort"]).toBe("ascending");
    expect(render("mass").header.props["aria-sort"]).toBe("none");
  });

  it("starts in subsystem order and returns to it after another column", () => {
    const standard = [1, 2, 0, 3, 4];
    const table = (column: Column) => {
      const result = useTableSort(items, comparators, "group");
      return { ...result, header: Th({ ...result.headerProps(column), children: column }) };
    };
    const check = (column: Column, direction: string, order: number[]) => {
      const result = table(column);
      expect(result.header.props["aria-sort"]).toBe(direction);
      expect(ids(result.rows)).toEqual(expected(order));
    };
    check("group", "ascending", standard);
    click(table("group").header);
    check("group", "descending", [0, 1, 2, 3, 4]);
    click(table("group").header);
    check("group", "ascending", standard);
    click(table("id").header);
    check("id", "ascending", [3, 1, 2, 0, 4]);
    check("group", "none", [3, 1, 2, 0, 4]);
    click(table("id").header);
    click(table("id").header);
    check("id", "none", standard);
    check("group", "ascending", standard);
  });

  it("connects all nine headers and sorted rows in PartsTable", () => {
    const props = { design, items, selected: null, onSelect: vi.fn() };
    const table = PartsTable(props);
    const head = table.props.head;
    const headers: ReactElement<ComponentProps<typeof Th>>[] = head.type(head.props).props.children;
    expect(headers).toHaveLength(9);
    expect(headers.map((header) => header.props.sort?.direction)).toEqual(
      headers.map((_, i) => (i === 1 ? "ascending" : "none")),
    );
    const shown: ReactElement<{ p: PartRow }>[] = table.props.children;
    expect(shown.map((row) => row.props.p.id)).toEqual(expected([1, 2, 0, 3, 4]));
    click(Th(headers[0]!.props));
    const sorted = PartsTable(props);
    const rows: ReactElement<{ p: PartRow; onSelect: () => void }>[] = sorted.props.children;
    expect(rows.map((row) => row.props.p.id)).toEqual(expected([3, 1, 2, 0, 4]));
    fire(rows[0]!, "onSelect");
    expect(props.onSelect).toHaveBeenCalledWith("empty");
  });
});
