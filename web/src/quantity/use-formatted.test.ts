import { expect, it } from "vitest";
import { formatKey } from "./format-batch";
import { keptWhileSameUnit } from "./use-formatted";

const key = formatKey({ si: 300, dimension: "temperature", unit: null });

it("同じ次元・単位で値だけ変わったときは、前の文字列を出し続ける", () => {
  expect(keptWhileSameUnit("300 K", key, { dimension: "temperature", unit: null })).toBe("300 K");
});

it("次元や単位が変わったときは、前の単位の文字列を出さない", () => {
  expect(keptWhileSameUnit("300 K", key, { dimension: "power", unit: null })).toBeUndefined();
  expect(keptWhileSameUnit("300 K", key, { dimension: "temperature", unit: "degC" })).toBe(
    undefined,
  );
  expect(
    keptWhileSameUnit(undefined, undefined, { dimension: "power", unit: null }),
  ).toBeUndefined();
});
