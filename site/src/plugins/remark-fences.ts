/**
 * コードブロックの記法のうち、GitHub が特別に描くものを変換する remark プラグイン。
 * - ```` ```math ````: 数式ブロックにする（rehype-katex が描く。`$$…$$` と同じ）。
 * - ```` ```mermaid ````: ビルド時に SVG にして `<div class="diagram">` に入れる（lib/diagram.ts）。
 *   描けない図があれば、ファイルと行を示してビルドを止める。
 */
import type { Code, Html, Parent, Root } from "mdast";
import type { Plugin } from "unified";
import { visit } from "unist-util-visit";
import { renderDiagram } from "../lib/diagram.ts";

const remarkFences: Plugin<[], Root> = () => async (tree, file) => {
  const diagrams: { node: Code; parent: Parent; index: number }[] = [];
  visit(tree, "code", (node, index, parent) => {
    if (!parent || index === undefined) return;
    if (node.lang === "math") {
      // remark-math が `$$…$$` に付けるものと同じ形にする。
      parent.children[index] = {
        type: "math",
        value: node.value,
        data: {
          hName: "pre",
          hChildren: [
            {
              type: "element",
              tagName: "code",
              properties: { className: ["language-math", "math-display"] },
              children: [{ type: "text", value: node.value }],
            },
          ],
        },
      } as never;
    } else if (node.lang === "mermaid") {
      diagrams.push({ node, parent, index });
    }
  });
  for (const [i, { node, parent, index }] of diagrams.entries()) {
    try {
      const svg = await renderDiagram(`diagram-${i + 1}`, node.value);
      parent.children[index] = { type: "html", value: `<div class="diagram">${svg}</div>` } as Html;
    } catch (error) {
      file.fail(error instanceof Error ? error.message : String(error), node);
    }
  }
};

export default remarkFences;
