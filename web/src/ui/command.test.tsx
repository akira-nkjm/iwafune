import { Children, type ReactElement, type ReactNode } from "react";
import { describe, expect, it } from "vitest";
import { findElement } from "@/test/elements";
import { CommandDialog, CommandInput, CommandList } from "./command";
import { DialogContent, DialogTitle } from "./dialog";

describe("CommandDialog", () => {
  const tree = CommandDialog({ title: "検索", description: "移動", children: <p>中身</p> });

  it("タイトルと説明は呼び手が渡したものを使い、英語の固定の既定を持たない", () => {
    const bare = CommandDialog({} as Parameters<typeof CommandDialog>[0]);
    const text = JSON.stringify(bare, (_, v) => (typeof v === "function" ? undefined : v));
    expect(text).not.toContain("Command Palette");
    expect(text).not.toContain("Search for a command");
    expect(findElement(tree, (p) => p.children === "検索")).not.toBeNull();
  });

  it("sr-only のタイトルと説明は DialogContent の中にある（閉じているとき DOM に残さない）", () => {
    const root = tree as ReactElement<{ children: ReactNode }>;
    const direct = Children.toArray(root.props.children) as ReactElement<{ children: ReactNode }>[];
    expect(direct).toHaveLength(1);
    expect(direct[0]?.type).toBe(DialogContent);
    const inside = findElement(direct[0]?.props.children, (p) => p.className === "sr-only");
    expect(inside).not.toBeNull();
    expect(findElement(root.props.children, (p) => p.children === "検索")?.type).toBe(DialogTitle);
  });
});

describe("CommandList", () => {
  it("最大の高さは、ダイアログの上端（画面の上から 1/3）から下に収まる範囲に抑える", () => {
    const list = CommandList({}) as ReactElement<{ className: string }>;
    expect(list.props.className).toContain("dvh");
  });
});

describe("CommandInput", () => {
  it("入力欄は InputGroup のフォーカス表示（枠とリング）に反応する data-slot を持つ", () => {
    const input = CommandInput({});
    const control = findElement(input, (p) => p["data-slot"] === "input-group-control");
    expect(control).not.toBeNull();
  });
});
