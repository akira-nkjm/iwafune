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
  const pending = (unread?: DesignView) =>
    new Map<string, PendingPos>([["bus", { pos: at(50), unread }]]);
  const next = { ...fixture };

  it("読み直した設計に同じ位置が入るまで残す", () => {
    expect(unsettled(pending(), stored(0), fixture).size).toBe(1);
    expect(unsettled(pending(), stored(90), next).size).toBe(1);
    expect(unsettled(pending(), stored(50), next).size).toBe(0);
  });

  it("保存のあと読み直せなかったら、次に読み直すまで残し、読み直したらその位置に従う", () => {
    expect(unsettled(pending(fixture), stored(0), fixture).size).toBe(1);
    expect(unsettled(pending(fixture), stored(90), next).size).toBe(0);
  });
});
