import { describe, expect, it } from "vitest";
import { fixture } from "@/test/fixture";
import {
  editManeuverText,
  emptyManeuverText,
  maneuverCommand,
  thrusterOptions,
} from "./maneuver-form";

describe("マヌーバの欄 → fune maneuver add|set の引数", () => {
  it("ID が空なら送らず、打った文字列は読まずにそのまま渡す", () => {
    expect(maneuverCommand(emptyManeuverText(), true)).toBeNull();
    const text = { ...emptyManeuverText(), id: "RAISE", altitude: "600 km", sunlit_only: "true" };
    expect(maneuverCommand(text, true)).toEqual({ command: "maneuver_add", ...text });
    expect(maneuverCommand(text, false)?.command).toBe("maneuver_set");
  });

  it("出発・到着の日（depart・arrive）も読まずにそのまま渡す", () => {
    const text = {
      ...emptyManeuverText(),
      id: "MARS",
      body: "mars",
      depart: "2028-12-10T00:00:00Z",
      arrive: "2029-09-25T00:00:00Z",
    };
    expect(maneuverCommand(text, true)).toEqual({ command: "maneuver_add", ...text });
  });

  it("出発の噴射を行うもの（departure_by）も読まずにそのまま渡す", () => {
    const text = {
      ...emptyManeuverText(),
      id: "MARS",
      body: "mars",
      depart: "2028-12-10T00:00:00Z",
      arrive: "2029-09-25T00:00:00Z",
      departure_by: "launcher",
    };
    expect(maneuverCommand(text, false)).toEqual({ command: "maneuver_set", ...text });
  });

  it("途中のスイングバイ（flybys）も読まずにそのまま渡す（編集で黙って落とさない）", () => {
    const text = {
      ...emptyManeuverText(),
      id: "MARS",
      body: "mars",
      depart: "2028-10-01T00:00:00Z",
      arrive: "2030-03-01T00:00:00Z",
      flybys: ["venus@2029-01-10T00:00:00Z,min_altitude=400 km", "earth@2029-06-01T00:00:00Z"],
    };
    expect(maneuverCommand(text, false)).toEqual({ command: "maneuver_set", ...text });
  });

  it("スラスタの選択肢は API の maneuver_thruster で選ぶ（役割は見ない）", () => {
    const parts = fixture.parts.map((p, i) => ({ ...p, maneuver_thruster: i === 0 }));
    const options = thrusterOptions({ ...fixture, parts });
    expect(options.map((o) => o.value)).toEqual([parts[0]?.id]);
  });
});

describe("欄を書き換えたとき、隠れる欄の値を残さない", () => {
  const base = {
    ...emptyManeuverText(),
    id: "MARS",
    body: "mars",
    depart: "2028-12-10T00:00:00Z",
    arrive: "2029-09-25T00:00:00Z",
    departure_by: "impulsive",
    flybys: ["venus@2029-02-01T00:00:00Z"],
  };

  it("出発日を空にすると、隠れるスイングバイの値を捨てる", () => {
    const next = editManeuverText(base, "depart", "");
    expect(next.depart).toBe("");
    expect(next.flybys ?? []).toEqual([]);
    expect(next.arrive).toBe(base.arrive);
  });

  it("天体を空にすると、隠れる出発・到着・出発を行うもの・スイングバイを捨てる", () => {
    const next = editManeuverText(base, "body", "");
    for (const key of ["depart", "arrive", "departure_by"] as const)
      expect(next[key] ?? "").toBe("");
    expect(next.flybys ?? []).toEqual([]);
  });

  it("ほかの書き換えでは値を残す", () => {
    const next = editManeuverText(base, "altitude", "600 km");
    expect(next).toEqual({ ...base, altitude: "600 km" });
    expect(editManeuverText(base, "depart", "2029-01-01T00:00:00Z").flybys).toEqual(base.flybys);
  });
});
