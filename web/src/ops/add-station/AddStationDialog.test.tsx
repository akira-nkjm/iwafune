import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import type { CommandText, Op } from "@/api/types";
import { getT } from "@/i18n";
import { AddStationDialog } from "./AddStationDialog";

const state = vi.hoisted(() => ({ error: null as string | null }));

vi.mock("@/i18n", async (original) => ({
  ...(await original<typeof import("@/i18n")>()),
  useT: () => getT(),
}));
vi.mock("@/api/ops", () => ({
  useCommandOps: (c: CommandText | null) => ({
    ops: c as unknown as Op[] | null,
    error: state.error,
  }),
}));
vi.mock("@/ops/use-op-check", () => ({
  useOpCheck: () => ({ failed: false, previewError: null, ok: true, pending: false, result: null }),
}));
vi.mock("@/ops/OpDialog", () => ({
  OpDialog: ({ children }: { children?: ReactNode }) => <div>{children}</div>,
}));

it("ID の誤りの文は、ID の入力欄に aria-describedby で関連付ける", () => {
  state.error = "id already exists";
  const html = renderToStaticMarkup(<AddStationDialog onOpenChange={() => {}} />);
  state.error = null;
  expect(html).toMatch(/id="gs-id"[^>]*aria-describedby="gs-id-note"/);
  expect(html).toMatch(/<p id="gs-id-note"[^>]*>id already exists/);
});

it("誤りが無いときは関連付けない", () => {
  const html = renderToStaticMarkup(<AddStationDialog onOpenChange={() => {}} />);
  expect(html).not.toContain("aria-describedby");
});
