import { describe, expect, it } from "vitest";
import type { OrbitViewRotatingFrame } from "@/api/types";
import { ja } from "@/i18n/ja";
import type { AxisEnds } from "@/kit/scene3d/AxisGizmo";
import { sunEarthFrame } from "@/test/orbit-view";
import { heliocentricAxes, inertialAxes, rotatingAxes } from "./axis-ends";
import { partnerAt } from "./rotating-model";

const m = ja.conditions.viewer;
const names = (a: AxisEnds) => [a.px.name, a.py.name, a.pz.name, a.mx.name, a.my.name, a.mz.name];

/** 地球–月の座標系（原点を選ぶ） */
function earthMoon(origin: "earth" | "moon"): OrbitViewRotatingFrame {
  const [body, other] = sunEarthFrame.bodies;
  if (!body || !other) throw new Error("the fixture has no bodies");
  const named = (id: "earth" | "moon") => ({
    ...(id === origin ? body : other),
    body: id,
    name: id === "earth" ? { label: "地球", label_en: "Earth" } : { label: "月", label_en: "Moon" },
  });
  return {
    ...sunEarthFrame,
    primary: "earth",
    secondary: "moon",
    origin,
    bodies: [named("earth"), named("moon")],
  };
}

describe("3D の図の座標系の軸の名前", () => {
  it("慣性系と日心の図は、+x が春分点。+z は地球の北と黄道の北", () => {
    expect(names(inertialAxes(m))).toEqual(["春分点", "y", "北", undefined, undefined, undefined]);
    expect(names(heliocentricAxes(m)).slice(0, 4)).toEqual(["春分点", "y", "黄道北", undefined]);
  });

  it("太陽–地球 固定では、−x が太陽（API の太陽の位置と同じ向き）", () => {
    const axes = rotatingAxes(sunEarthFrame, m);
    expect(names(axes)).toEqual(["反太陽", "公転", "北", "太陽", undefined, undefined]);
    expect(partnerAt(sunEarthFrame, 0)?.[0]).toBeLessThan(0);
    // +z の北は公転面の北で、地球の北極ではない
    expect(axes.pz.note).toContain("地球の公転面");
  });

  it("地球–月 固定では、原点が地球なら +x が月、原点が月なら −x が地球", () => {
    expect(names(rotatingAxes(earthMoon("earth"), m)).slice(0, 4)).toEqual([
      "月",
      "公転",
      "北",
      undefined,
    ]);
    const moon = rotatingAxes(earthMoon("moon"), m);
    expect(names(moon).slice(0, 4)).toEqual(["反地球", "公転", "北", "地球"]);
    // どちらの原点でも、公転するのは月
    expect(moon.py.note).toContain("月");
  });
});
