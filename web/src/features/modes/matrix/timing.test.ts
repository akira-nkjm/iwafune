import { expect, it } from "vitest";
import { qv } from "@/test/fixture";
import { isUnspecified, timingCommand, timingFields } from "./timing";

it("any と空の欄は旗を書かないのと同じで、オフセットは開始の基準があるときだけ送る", () => {
  expect(timingCommand("MISSION", { when: "any", start: null, offset: "5 min" })).toEqual({
    command: "mode_timing",
    mode: "MISSION",
    when: null,
    start: null,
    offset: null,
  });
  expect(timingCommand("MISSION", { when: "sunlit", start: null, offset: "" })).toMatchObject({
    when: "sunlit",
    start: null,
  });
  expect(
    timingCommand("DOWNLINK", { when: null, start: "eclipse_exit", offset: " -5 min " }),
  ).toEqual({
    command: "mode_timing",
    mode: "DOWNLINK",
    when: null,
    start: "eclipse_exit",
    offset: "-5 min",
  });
});

it("保存されたモードの指定を欄の値にし、何も無ければ指定なし", () => {
  const empty = timingFields({ when: null, start: null });
  expect(empty).toEqual({ when: null, start: null, offset: "" });
  expect(isUnspecified(empty)).toBe(true);
  expect(isUnspecified({ when: "any", start: null, offset: "" })).toBe(true);
  const set = timingFields({
    when: "eclipse",
    start: { from: "eclipse_entry", offset: qv(2, "min", "Time") },
  });
  expect(set).toEqual({ when: "eclipse", start: "eclipse_entry", offset: "2 min" });
  expect(isUnspecified(set)).toBe(false);
});

it("オフセットの欄の初期値は書かれたままの数値と単位（表示の桁に丸めない）", () => {
  // 表示（display）は桁を丸めるので、そのまま入れて保存すると保存済みの値が気づかれずに丸まる
  const offset = { ...qv(1.234, "min", "Time"), display: "1.2 min" };
  expect(timingFields({ when: null, start: { from: "eclipse_exit", offset } }).offset).toBe(
    "1.234 min",
  );
});
