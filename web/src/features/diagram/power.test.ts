import { describe, expect, it } from "vitest";
import type { NetView } from "@/api/types";
import { deltaE } from "@/lib/color";
import { cssColorTokens, cssColorTokensDark } from "@/lib/tone";
import { fixture } from "@/test/fixture";
import { layerOf, powerCategories, RAIL_COLORS, SIGNAL_COLORS } from "./power";

const power = fixture.nets.find((n) => n.kind === "power") as NetView;

describe("ネットの層と系統", () => {
  it("戻り（GND）は API の is_return だけで決める（ID や表示名は見ない）", () => {
    const named = { ...power, id: "GND", label: "GND リターン", is_return: false };
    expect(layerOf(named)).toBe("power");
    const ret = { ...power, id: "P0", is_return: true, power_class: "return" as const };
    expect(layerOf(ret)).toBe("gnd");
    const categories = powerCategories({ ...fixture, nets: [ret] });
    expect(categories.get("P0")?.key).toBe("gnd");
  });
  it("系統は API の power_class で決め、安定化レールだけ電圧ごとに色を分ける", () => {
    const rail = (si: number, display: string) =>
      ({ ...power.rail, si, display }) as NetView["rail"];
    const nets: NetView[] = [
      { ...power, id: "B", power_class: "battery" },
      { ...power, id: "S", power_class: "solar" },
      { ...power, id: "U", power_class: "unregulated", rail: null },
      { ...power, id: "R5", power_class: "regulated", rail: rail(5, "5 V") },
      { ...power, id: "R12", power_class: "regulated", rail: rail(12, "12 V") },
      { ...power, id: "R5b", power_class: "regulated", rail: rail(5, "5 V") },
    ];
    const c = powerCategories({ ...fixture, nets });
    expect(["B", "S", "U"].map((id) => c.get(id)?.key)).toEqual([
      "battery",
      "solar",
      "unregulated",
    ]);
    expect(c.get("R12")?.order).toBe(40);
    expect(c.get("R5")?.order).toBe(41);
    expect(c.get("R5b")?.key).toBe(c.get("R5")?.key);
  });
  it("データと RF は信号の層", () => {
    for (const n of fixture.nets.filter((x) => x.kind !== "power")) {
      expect(layerOf(n)).toBe("signal");
    }
  });
});

describe.each([
  ["明るい配色", cssColorTokens()],
  ["暗い配色", cssColorTokensDark()],
])("線の色: %s", (_, css) => {
  /** `var(--color-…)` → その配色の hex */
  const hex = (color: string) => {
    const name = /^var\((--[\w-]+)\)$/.exec(color)?.[1];
    const value = css.match(new RegExp(`${name}: (#[0-9a-f]{6});`))?.[1];
    if (!value) throw new Error(`色が無い: ${color}`);
    return value;
  };
  const nets: NetView[] = (["battery", "solar", "unregulated"] as const).map((power_class) => ({
    ...power,
    id: power_class,
    is_return: false,
    rail: null,
    power_class,
  }));
  const colors = [
    ...[...powerCategories({ ...fixture, nets }).values()].map((c) => c.color),
    ...RAIL_COLORS,
  ];

  it("電源のどの系統も、データの青とはっきり違う（OKLab ΔE ≥ 0.15）", () => {
    expect(colors).toHaveLength(3 + RAIL_COLORS.length);
    expect(colors.filter((c) => deltaE(hex(c), hex(SIGNAL_COLORS.data)) < 0.15)).toEqual([]);
  });

  it("電源の系統どうしと RF は、互いに見分けられる（OKLab ΔE ≥ 0.08）", () => {
    const all = [...colors, SIGNAL_COLORS.rf];
    const close = all.flatMap((a, i) =>
      all.slice(i + 1).flatMap((b) => (deltaE(hex(a), hex(b)) < 0.08 ? [`${a} / ${b}`] : [])),
    );
    expect(close).toEqual([]);
  });
});
