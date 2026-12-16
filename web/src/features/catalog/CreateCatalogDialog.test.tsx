import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import { fixture } from "@/test/fixture";
import { CreateCatalogDialog } from "./CreateCatalogDialog";
import { chosenScope } from "./catalog";

vi.mock("@/api/labels", () => ({ useEnumOptions: () => [] }));
vi.mock("@/ops/use-op-check", () => ({ useOpCheck: () => ({ failed: false }) }));
vi.mock("@/ops/OpDialog", () => ({
  OpDialog: ({ children }: { children: ReactNode }) => <div>{children}</div>,
}));

describe("カタログ品を作るダイアログ", () => {
  it("名前と種別は必須の欄として示す", () => {
    const html = renderToStaticMarkup(
      <CreateCatalogDialog design={fixture} open onOpenChange={() => {}} onDone={() => {}} />,
    );
    expect(html).toMatch(
      /id="cat-name"[^>]*aria-required="true"|aria-required="true"[^>]*id="cat-name"/,
    );
    expect(html).toMatch(
      /id="cat-kind"[^>]*aria-required="true"|aria-required="true"[^>]*id="cat-kind"/,
    );
  });

  it("選んだ置き先が書き込めるカタログから消えたら、先頭に戻す", () => {
    expect(chosenScope(["a", "b"], "b")).toBe("b");
    expect(chosenScope(["a"], "b")).toBe("a");
    expect(chosenScope([], "b")).toBe("");
  });
});
