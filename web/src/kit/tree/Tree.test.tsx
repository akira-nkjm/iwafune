import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { getT } from "@/i18n";
import { scrollTargetKey, Tree } from "./Tree";
import type { TreeNode } from "./tree-nodes";

type Item = { id: string };
const leaf = (id: string): TreeNode<Item> => ({
  key: `item/${id}`,
  label: id,
  item: { id },
  children: [],
});
const render = (nodes: TreeNode<Item>[]) =>
  renderToStaticMarkup(
    <Tree
      nodes={nodes}
      selected={null}
      onSelect={() => {}}
      label="t"
      renderItem={(_, label) => <span>{label}</span>}
    />,
  );

describe("Tree toolbar", () => {
  const t = getT().common;
  it("shows expand-all and collapse-all buttons with names and titles when there are folders", () => {
    const html = render([{ key: "folder/a", label: "a", children: [leaf("X")] }]);
    expect(html).toContain(`aria-label="${t.expandAll}"`);
    expect(html).toContain(`title="${t.collapseAll}"`);
    // 初期状態はすべて開いているので「開く」は無効、「閉じる」は有効
    const button = (name: string) =>
      html.match(new RegExp(`<button[^>]*aria-label="${name}"[^>]*>`))?.[0];
    expect(button(t.expandAll)).toContain(' disabled=""');
    expect(button(t.collapseAll)).not.toContain(' disabled=""');
  });
  it("has no buttons when there are no folders", () => {
    const html = render([leaf("X"), leaf("Y")]);
    expect(html).not.toContain(t.expandAll);
    expect(html).not.toContain(t.collapseAll);
  });
});

describe("scrollTargetKey（選んだ行へのスクロール先）", () => {
  const row = (key: string, id?: string) => ({ node: { key, item: id ? { id } : undefined } });
  // 同じ品が複数のフォルダーに出る（タグ分類）
  const rows = [row("a", "X"), row("a/x", "X"), row("b", "Y")];

  it("同じ品の行が複数あるとき、押した（フォーカスしている）行へ送る", () => {
    expect(scrollTargetKey(rows, "X", "a/x")).toBe("a/x");
  });

  it("フォーカスが選択と関係ない行なら、最初に一致した行", () => {
    expect(scrollTargetKey(rows, "X", "b")).toBe("a");
    expect(scrollTargetKey(rows, "X", null)).toBe("a");
  });

  it("選択を変えずフォーカスだけ別の品へ動いたら、前に送った行のまま（先頭の一致行へ戻さない）", () => {
    const previous = { selected: "X", key: "a/x" };
    expect(scrollTargetKey(rows, "X", "b", previous)).toBe("a/x");
    // 選択が変われば追従し、前の行が消えていれば最初の一致行
    expect(scrollTargetKey(rows, "Y", "b", previous)).toBe("b");
    expect(scrollTargetKey(rows.slice(0, 1).concat(rows.slice(2)), "X", "b", previous)).toBe("a");
    // 同じ品の別の行を押したときは、その行へ
    expect(scrollTargetKey(rows, "X", "a", previous)).toBe("a");
  });

  it("選択が無い・見つからなければ undefined", () => {
    expect(scrollTargetKey(rows, null, "a")).toBeUndefined();
    expect(scrollTargetKey(rows, "Z", null)).toBeUndefined();
  });
});
