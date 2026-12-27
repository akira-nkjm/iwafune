import { describe, expect, it } from "vitest";
import type { AttributeDefView, ValueView } from "@/api/types";
import { addableAttributes, addTarget, mustEditInRow, selectAddAttr } from "./add-value";

const def = (id: string, input: AttributeDefView["input"], by_state = false) =>
  ({ id, input, by_state }) as AttributeDefView;

describe("カタログ品に足せる値", () => {
  it("量だけでなく、選ぶ・部品を選ぶ・打つ属性も足せる。欄で直せないものは除く", () => {
    const attrs = [
      def("mass", { kind: "quantity", dimension: "Mass", by_state: false }),
      def("propellant", { kind: "text" }),
      def("tank", { kind: "choice", choices: [] }),
      def("inertia", { kind: "read_only", reason: "tensor" }),
    ];
    expect(addableAttributes(attrs).map((a) => a.id)).toEqual(["mass", "propellant", "tank"]);
  });

  it("状態ごとの属性は、品に状態があれば状態を選び、状態を持たない品には共通の値として足せる", () => {
    const byState = def("hk_rate", { kind: "quantity", dimension: null, by_state: true }, true);
    expect(addTarget(byState, [], "", "5")).toEqual({ state: null, text: "5" });
    expect(addTarget(byState, ["on", "off"], "", "5")).toBeNull();
    expect(addTarget(byState, ["on", "off"], "on", "5")).toEqual({ state: "on", text: "5" });
    expect(addTarget(def("mass", { kind: "text" }), ["on"], "on", "x")).toEqual({
      state: null,
      text: "x",
    });
    expect(addTarget(byState, [], "", "")).toBeNull();
  });
});

describe("mustEditInRow（書かれているベクトル・ノズルは、足さずに行で直す）", () => {
  const written = { origin: "override", value: { type: "nozzles", nozzles: [] } } as unknown;
  const unset = { origin: "unset", value: { type: "unset" } } as unknown;
  it.each(["vector", "nozzles"] as const)("%s", (kind) => {
    const attr = def("x", kind === "vector" ? { kind, dimension: null } : { kind });
    expect(mustEditInRow(attr, written as ValueView)).toBe(true);
    expect(mustEditInRow(attr, unset as ValueView)).toBe(false);
    expect(mustEditInRow(attr, undefined)).toBe(false);
  });
  it("ほかの種類は、書かれていても足す操作で置き換えられる", () => {
    expect(mustEditInRow(def("x", { kind: "text" }), written as ValueView)).toBe(false);
  });
});

describe("selectAddAttr（属性を切り替えたら、前の属性で検証した値を捨てる）", () => {
  it("text を null に戻し、属性だけ替える", () => {
    const next = selectAddAttr({ attr: "mass", state: "on", text: "5" }, "name");
    expect(next).toEqual({ attr: "name", state: "on", text: null });
  });
});
