import { expect, it } from "vitest";
import type { DesignView } from "@/api/types";
import { fixture } from "@/test/fixture";
import { savedLayout, savedView } from "./saved";

it("views を返さない（古い）サーバーの設計でも、保存された図は無いものとして読む", () => {
  const old = { ...fixture, views: undefined } as unknown as DesignView;
  expect(savedView(old, "diagram")).toBeUndefined();
  expect(savedView(undefined, "diagram")).toBeUndefined();
  expect(savedLayout(old, "diagram").size).toBe(0);
});
