import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { QuantityView, ThermalNodeTemperature } from "@/api/types";
import { ThermalEffect } from "./ThermalSaveBar";

const q = (display: string): QuantityView => ({
  value: 1,
  unit: "degC",
  si: 1,
  dimension: "Temperature",
  display,
});

const node = (max: string): ThermalNodeTemperature => ({
  node: "BAT",
  min: q("5 °C"),
  max: q(max),
  verdict: "ok",
});

type Temperatures = ThermalNodeTemperature[] | null;
const html = (before: Temperatures, after: Temperatures, working = false) =>
  renderToStaticMarkup(<ThermalEffect before={before} after={after} working={working} />);

const same = /No temperature changes|温度は変わりません/;
const unavailable = /cannot be compared|温度を比べられません/;

describe("ThermalEffect", () => {
  it("shows a changed node, and says so when nothing changes", () => {
    expect(html([node("20 °C")], [node("25 °C")])).toContain("20 °C → 25 °C");
    expect(html([node("20 °C")], [node("20 °C")])).toMatch(same);
  });

  it("does not call a missing result unchanged", () => {
    for (const [before, after] of [
      [null, null],
      [[node("20 °C")], null],
      [null, [node("20 °C")]],
    ] satisfies [Temperatures, Temperatures][]) {
      const out = html(before, after);
      expect(out).toMatch(unavailable);
      expect(out).not.toMatch(same);
    }
    expect(html(null, null, true)).not.toMatch(unavailable);
  });
});
