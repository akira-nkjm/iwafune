import type { KeyboardEvent, ReactElement, ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";
import { getT } from "@/i18n";
import { CatalogPicker } from "./CatalogPicker";

vi.mock("@/i18n", async (original) => ({
  ...(await original<typeof import("@/i18n")>()),
  useT: () => getT(),
}));
// DOM が無い環境で、フックを使うコンポーネントを関数として呼んで要素の木を見る
vi.mock("react", async (original) => ({
  ...(await original<typeof import("react")>()),
  useState: (initial: unknown) => [initial, () => {}],
}));

type El = ReactElement<{ children?: ReactNode; onKeyDown?: (e: unknown) => void }>;

function walk(node: ReactNode, visit: (el: El) => void) {
  if (!node || typeof node !== "object") return;
  if (Array.isArray(node)) {
    for (const n of node) walk(n, visit);
    return;
  }
  const el = node as El;
  visit(el);
  walk(el.props?.children, visit);
}

describe("カタログの候補の欄", () => {
  it("入力欄では Enter を止めず（cmdk が選べる）、外側で止めてフォームを送らせない", () => {
    const tree = CatalogPicker({ options: [], value: "", onChange: () => {} });
    const handlers: { type: string; onKeyDown: (e: unknown) => void }[] = [];
    let inputHandler: unknown;
    walk(tree, (el) => {
      if (typeof el.type === "function" && el.type.name === "CommandInput")
        inputHandler = el.props.onKeyDown;
      else if (el.props?.onKeyDown)
        handlers.push({ type: String(el.type), onKeyDown: el.props.onKeyDown });
    });
    // 入力欄の onKeyDown が Enter を止めると、cmdk は選択を行わない
    expect(inputHandler).toBeUndefined();
    const outer = handlers[0];
    expect(outer).toBeDefined();
    const enter = { key: "Enter", preventDefault: vi.fn() } as unknown as KeyboardEvent;
    outer?.onKeyDown(enter);
    expect(enter.preventDefault).toHaveBeenCalled();
    const other = { key: "a", preventDefault: vi.fn() } as unknown as KeyboardEvent;
    outer?.onKeyDown(other);
    expect(other.preventDefault).not.toHaveBeenCalled();
  });
});
