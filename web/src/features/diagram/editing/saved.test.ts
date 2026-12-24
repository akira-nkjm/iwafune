import { describe, expect, it } from "vitest";
import type { DesignView, ViewNodePos } from "@/api/types";
import { fixture } from "@/test/fixture";
import { type PendingPos, savedLayout, savedView, unsettled } from "./saved";

it("views を返さない（古い）サーバーの設計でも、保存された図は無いものとして読む", () => {
  const old = { ...fixture, views: undefined } as unknown as DesignView;
  expect(savedView(old, "diagram")).toBeUndefined();
  expect(savedView(undefined, "diagram")).toBeUndefined();
  expect(savedLayout(old, "diagram").size).toBe(0);
});

describe("保存待ちの位置", () => {
  const at = (x: number): ViewNodePos => ({ id: "bus", x, y: 0, w: null, h: null });
  const stored = (x: number) => new Map([["bus", at(x)]]);
  const before = stored(0);
  const pending = (done: boolean) =>
    new Map<string, PendingPos>([["bus", { pos: at(50), before, done }]]);

  it("読み直した設計に同じ位置が入るまで残す", () => {
    expect(unsettled(pending(false), before).size).toBe(1);
    expect(unsettled(pending(false), stored(50)).size).toBe(0);
  });

  it("保存が済んだら、ほかの編集者が動かして位置が違っていても、読み直した設計に従う", () => {
    expect(unsettled(pending(true), stored(90)).size).toBe(0);
    expect(unsettled(pending(true), new Map()).size).toBe(0);
  });

  it("保存の前に設計が変わっただけなら残し、保存のあと読み直せていなければ残す", () => {
    expect(unsettled(pending(false), stored(90)).size).toBe(1);
    expect(unsettled(pending(true), before).size).toBe(1);
  });
});
