/**
 * 「入力 → 式 → 出力 → 判定」のような流れを、段ごとのカードにする remark プラグイン。
 * 目印 `<!-- flow -->` の次の表を対象にする: 列が段（見出しの行が段の名前）、行がその段の項目。
 * GitHub ではふつうの表として読める。
 */
import type { Html, Paragraph, Parent, PhrasingContent, Root, Table } from "mdast";
import type { Plugin } from "unified";
import { visit } from "unist-util-visit";

const MARKER = /^<!--\s*flow\s*-->$/;

/** hast の要素になる入れ物。 */
function box(hName: string, className: string, children: unknown[]): Paragraph {
  return {
    type: "paragraph",
    data: { hName, hProperties: { className: className.split(" ") } },
    children: children as PhrasingContent[],
  };
}

/** 表を、段のカードの並びにする。 */
export function flowFromTable(table: Table): Paragraph {
  const [head, ...rows] = table.children;
  const steps = (head?.children ?? []).map((cell, column) => {
    const items = rows
      .map((row) => row.children[column]?.children ?? [])
      .filter((children) => children.length > 0)
      .map((children) => box("li", "flow__item", children));
    return box("li", "flow__step", [
      box("p", "flow__title", cell.children),
      box("ul", "flow__items", items),
    ]);
  });
  return box("ol", "flow", steps);
}

const remarkFlow: Plugin<[], Root> = () => (tree) => {
  visit(tree, "html", (node: Html, index, parent: Parent | undefined) => {
    if (!parent || index === undefined || !MARKER.test(node.value.trim())) return;
    const next = parent.children[index + 1];
    if (next?.type !== "table") return;
    parent.children.splice(index, 2, flowFromTable(next));
  });
};

export default remarkFlow;
